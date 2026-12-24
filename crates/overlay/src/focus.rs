//! The focus sessions of the user: the plan they chose, the session that is running, how much they have worked, and the
//! decorations they have earned for the clock. Kept in `focus.json` in the data folder. The rules are in
//! `sim::focus`.

use crate::sim::focus::{Change, Piece, Plan, Slot, Timer, reward};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use tinyworld_backend::error::{AppError, AppResult};
use tinyworld_backend::i18n;
use tinyworld_backend::storage::write_atomic;

pub const FILE: &str = "focus.json";

/// The plan in minutes, as Settings sends it and as the file keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Minutes {
    work: u32,
    rest: u32,
    rounds: u32,
}

impl Default for Minutes {
    fn default() -> Self {
        Plan::default().into()
    }
}

impl From<Plan> for Minutes {
    fn from(Plan { work, rest, rounds }: Plan) -> Self {
        Self { work, rest, rounds }
    }
}

impl From<Minutes> for Plan {
    fn from(Minutes { work, rest, rounds }: Minutes) -> Self {
        Plan { work, rest, rounds }.sane()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct File {
    plan: Minutes,
    /// Rounds of work done, and their minutes.
    rounds: u32,
    minutes: u32,
    /// "2026-12-24" and the rounds done on that day.
    day: String,
    today: u32,
    /// Keys of pieces, in the order they were earned.
    owned: Vec<String>,
    placed: Vec<String>,
}

/// What a step of the running session brought.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct News {
    pub change: Change,
    /// The decoration for the round that is done.
    pub piece: Option<Piece>,
}

pub struct Focus {
    path: Option<PathBuf>,
    file: File,
    timer: Option<Timer>,
}

impl Focus {
    pub fn load(path: PathBuf) -> Self {
        let mut file: File = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                log!("focus.json is damaged, starting over: {e}");
                File::default()
            }),
            Err(_) => File::default(),
        };
        // Pieces this version does not know would count as owned forever.
        file.owned.retain(|key| Piece::from_key(key).is_some());
        let owned = file.owned.clone();
        file.placed.retain(|key| owned.contains(key));
        Self {
            path: Some(path),
            file,
            timer: None,
        }
    }

    pub fn timer(&self) -> Option<&Timer> {
        self.timer.as_ref()
    }

    pub fn start(&mut self) {
        self.timer = Some(Timer::new(self.file.plan.into()));
    }

    pub fn stop(&mut self) {
        self.timer = None;
    }

    pub fn skip_rest(&mut self) {
        if let Some(timer) = &mut self.timer {
            timer.skip_rest();
        }
    }

    /// Debug builds: the running phase has only this many seconds left.
    #[cfg(debug_assertions)]
    pub fn hurry(&mut self, seconds: f64) {
        if let Some(timer) = &mut self.timer {
            timer.left = timer.left.min(seconds);
        }
    }

    /// Debug builds: earns `keys` and puts them up. Nothing is saved.
    #[cfg(debug_assertions)]
    pub fn give<'a>(&mut self, keys: impl Iterator<Item = &'a str>) {
        for piece in keys.filter_map(Piece::from_key) {
            if !self.file.owned.contains(&piece.key()) {
                self.file.owned.push(piece.key());
            }
            self.put(piece);
        }
    }

    /// Moves the session on by `dt` seconds. `today` gives the day ("2026-12-24") a finished round counts for and `seed`
    /// picks its decoration.
    pub fn step(&mut self, dt: f64, today: impl FnOnce() -> String, seed: u64) -> Option<News> {
        let timer = self.timer.as_mut()?;
        let change = timer.step(dt)?;
        let minutes = timer.plan.work;
        if matches!(change, Change::Finished | Change::Slept) {
            self.timer = None;
        }
        let piece = matches!(change, Change::Rest | Change::Finished)
            .then(|| self.finish_round(minutes, &today(), seed))
            .flatten();
        Some(News { change, piece })
    }

    /// Counts a round of work and puts its decoration up. Something the user chose for that place gives way:
    /// they see at once what they got and can put the old one back.
    fn finish_round(&mut self, minutes: u32, today: &str, seed: u64) -> Option<Piece> {
        let file = &mut self.file;
        if file.day != today {
            file.day = today.to_owned();
            file.today = 0;
        }
        file.today += 1;
        file.rounds += 1;
        file.minutes += minutes;
        let owned: Vec<Piece> = file.owned.iter().filter_map(|key| Piece::from_key(key)).collect();
        let piece = reward(&owned, seed);
        if let Some(piece) = piece {
            file.owned.push(piece.key());
            self.put(piece);
        }
        if let Err(e) = self.save() {
            log!("Could not save focus.json: {}", e.message);
        }
        piece
    }

    fn put(&mut self, piece: Piece) {
        self.clear(piece.slot());
        self.file.placed.push(piece.key());
    }

    fn clear(&mut self, slot: Slot) {
        self.file
            .placed
            .retain(|key| Piece::from_key(key).is_some_and(|other| other.slot() != slot));
    }

    /// Puts an earned decoration in its place, or takes it away when it is there already.
    pub fn place(&mut self, key: &str) -> AppResult<()> {
        let piece = Piece::from_key(key)
            .filter(|_| self.file.owned.iter().any(|had| had == key))
            .ok_or_else(|| AppError::bad_request(i18n::t("errors.focusPiece")))?;
        let before = self.file.placed.clone();
        if self.file.placed.iter().any(|had| had == key) {
            self.clear(piece.slot());
        } else {
            self.put(piece);
        }
        self.save().inspect_err(|_| self.file.placed = before)
    }

    /// Changes the plan. A session that is running keeps the plan it started with.
    pub fn set_plan(&mut self, plan: Minutes) -> AppResult<()> {
        let before = std::mem::replace(&mut self.file.plan, Plan::from(plan).into());
        self.save().inspect_err(|_| self.file.plan = before)
    }

    /// The decoration in each place, in the order of `Slot::ALL`.
    pub fn placed(&self) -> [Option<Piece>; 4] {
        Slot::ALL.map(|slot| {
            (self.file.placed.iter())
                .filter_map(|key| Piece::from_key(key))
                .find(|piece| piece.slot() == slot)
        })
    }

    /// Everything Settings shows. `today` is a day like "2026-12-24".
    pub fn json(&self, today: &str) -> Value {
        json!({
            "plan": self.file.plan,
            "timer": self.timer.as_ref().map(|timer| json!({
                "working": timer.working(),
                "left": timer.left,
                "total": timer.total(),
                "round": timer.round,
                "rounds": timer.plan.rounds,
            })),
            "today": if self.file.day == today { self.file.today } else { 0 },
            "rounds": self.file.rounds,
            "minutes": self.file.minutes,
            "owned": self.file.owned,
            "placed": self.file.placed,
        })
    }

    fn save(&self) -> AppResult<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let bytes = serde_json::to_vec(&self.file).map_err(|e| AppError::internal(e.to_string()))?;
        write_atomic(path, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::focus::{COLORS, DECORATIONS};

    const DAY: &str = "2026-12-24";

    fn fresh() -> Focus {
        Focus {
            path: None,
            file: File::default(),
            timer: None,
        }
    }

    /// Runs the session to its next change.
    fn next(focus: &mut Focus, seed: u64) -> News {
        for _ in 0..10_000 {
            if let Some(news) = focus.step(1.0, || DAY.to_owned(), seed) {
                return news;
            }
        }
        panic!("the session never changed");
    }

    #[test]
    fn a_finished_round_brings_a_decoration_and_puts_it_up() {
        let mut focus = fresh();
        focus.start();
        let news = next(&mut focus, 7);
        assert_eq!(news.change, Change::Rest);
        let piece = news.piece.expect("no decoration");
        assert_eq!(focus.file.owned, [piece.key()]);
        assert!(focus.placed().contains(&Some(piece)));
        assert_eq!((focus.file.rounds, focus.file.minutes, focus.file.today), (1, 25, 1));
        // The end of a rest brings nothing.
        assert_eq!(
            next(&mut focus, 8),
            News {
                change: Change::Work,
                piece: None
            }
        );
        assert_eq!(focus.file.rounds, 1);
    }

    #[test]
    fn stopping_or_sleeping_brings_nothing() {
        let mut focus = fresh();
        focus.start();
        focus.step(100.0, || DAY.to_owned(), 1);
        focus.stop();
        assert_eq!(focus.step(5000.0, || DAY.to_owned(), 1), None);
        focus.start();
        let news = focus.step(5000.0, || DAY.to_owned(), 1).unwrap();
        assert_eq!((news.change, news.piece), (Change::Slept, None));
        assert!(focus.timer().is_none());
        assert_eq!(focus.file, File::default());
    }

    #[test]
    fn the_last_round_ends_the_session() {
        let mut focus = fresh();
        focus
            .set_plan(Minutes {
                work: 10,
                rest: 1,
                rounds: 1,
            })
            .unwrap();
        focus.start();
        let news = next(&mut focus, 3);
        assert_eq!(news.change, Change::Finished);
        assert!(news.piece.is_some());
        assert!(focus.timer().is_none());
    }

    #[test]
    fn rounds_go_on_counting_once_everything_is_earned() {
        let mut focus = fresh();
        for seed in 0..(DECORATIONS.len() * COLORS) as u64 {
            assert!(focus.finish_round(25, DAY, seed).is_some());
        }
        assert_eq!(focus.finish_round(25, DAY, 99), None);
        assert_eq!(focus.file.rounds, (DECORATIONS.len() * COLORS) as u32 + 1);
        assert!(focus.placed().iter().all(Option::is_some));
        assert_eq!(focus.file.placed.len(), 4);
    }

    #[test]
    fn today_starts_again_on_another_day() {
        let mut focus = fresh();
        focus.finish_round(25, "2026-12-23", 1);
        assert_eq!(focus.json("2026-12-23")["today"], 1);
        assert_eq!(focus.json(DAY)["today"], 0);
        focus.finish_round(25, DAY, 2);
        assert_eq!(focus.json(DAY)["today"], 1);
        assert_eq!(focus.json(DAY)["rounds"], 2);
    }

    #[test]
    fn only_earned_pieces_can_be_placed_and_a_second_press_takes_them_away() {
        let mut focus = fresh();
        focus.file.owned = vec!["plant-0".into(), "globe-1".into()];
        assert!(focus.place("mug-0").is_err());
        assert!(focus.place("nothing").is_err());
        focus.place("plant-0").unwrap();
        assert_eq!(focus.placed()[3], Piece::from_key("plant-0"));
        // One place holds one piece.
        focus.place("globe-1").unwrap();
        assert_eq!(focus.file.placed, ["globe-1"]);
        focus.place("globe-1").unwrap();
        assert_eq!(focus.placed(), [None; 4]);
    }

    #[test]
    fn the_file_comes_back_as_it_was_and_unknown_pieces_are_dropped() {
        let dir = std::env::temp_dir().join(format!("tinyworld-focus-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let mut focus = Focus::load(path.clone());
        focus.finish_round(25, DAY, 5);
        focus
            .set_plan(Minutes {
                work: 50,
                rest: 10,
                rounds: 2,
            })
            .unwrap();
        assert_eq!(Focus::load(path.clone()).file, focus.file);
        std::fs::write(
            &path,
            br#"{"owned":["mug-2","rocket-0"],"placed":["rocket-0","mug-2","plant-0"]}"#,
        )
        .unwrap();
        let loaded = Focus::load(path.clone());
        assert_eq!(loaded.file.owned, ["mug-2"]);
        assert_eq!(loaded.file.placed, ["mug-2"]);
        assert_eq!(loaded.file.plan, Minutes::default());
        std::fs::write(&path, b"not json").unwrap();
        assert_eq!(Focus::load(path).file, File::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
