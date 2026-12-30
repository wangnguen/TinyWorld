//! Focus sessions: the clock runs, a pet studies beside it while the user works, and Settings, the tray and the pet tell
//! about every change. The rules are in `sim::focus`, the store in `crate::focus`, the drawing in `crate::study_corner`.

use super::App;
use super::music::hover_fade;
use crate::focus::{Minutes, News};
use crate::random::random;
use crate::sim::focus::Change;
use crate::sim::music::{Area, FADE_TIME};
use crate::sim::world::{Corner, StudyPlace};
use crate::sim::{Point, tuning as t};
use crate::study_corner::{self, Placed};
use serde_json::Value;
use std::time::Instant;
use tinyworld_backend::error::AppResult;
use tinyworld_backend::events::FOCUS_CHANGED;

/// How clear the clock stays under the cursor: what is behind it shows, and the time can still be read.
const HOVER_ALPHA: f64 = 0.5;

/// The clock as it was drawn last. It fades out like this once the session is over, and before it stands somewhere else.
pub(super) struct Study {
    /// 0 to 1.
    pub(super) fade: f64,
    /// The cursor is over it (0 to 1, smoothed).
    pub(super) hover: f32,
    /// When the clock last moved on.
    at: Instant,
    /// Where it stands and how much room it takes there.
    place: Option<(StudyPlace, f64)>,
    area: Option<Area>,
    placed: Placed,
    working: bool,
    left: f64,
}

impl Study {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            fade: 0.0,
            hover: 0.0,
            at: now,
            place: None,
            area: None,
            placed: [None; 4],
            working: false,
            left: 0.0,
        }
    }
}

fn today() -> String {
    jiff::Zoned::now().date().to_string()
}

impl App {
    /// Moves the clock on, also while the pets are hidden or paused.
    pub(super) fn step_focus(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.study.at).as_secs_f64();
        self.study.at = now;
        self.seat_student();
        // The clock never jumps: it fades out, moves and comes back.
        let place = self.study_place();
        if self.study.fade <= 0.0 {
            self.study.place = place;
        }
        let step = dt / FADE_TIME;
        self.study.fade = if place.is_some() && place == self.study.place {
            (self.study.fade + step).min(1.0)
        } else {
            (self.study.fade - step).max(0.0)
        };
        if self.focus.timer().is_none() {
            return;
        }
        let round = self.focus.timer().map_or(1, |timer| timer.round);
        let seed = (random() * 4_294_967_296.0) as u64;
        if let Some(news) = self.focus.step(dt, today, seed) {
            let student = self.world.student();
            self.focus_changed();
            self.tell_focus(news, round, student);
        }
    }

    /// Starts a session with the plan from Settings. One that is running goes on.
    pub(crate) fn start_focus(&mut self) {
        if self.focus.timer().is_some() {
            return;
        }
        self.study.at = Instant::now();
        self.focus.start();
        self.focus_changed();
        self.say_focus("start", &[], None);
    }

    /// Ends the session early. The round that was running brings nothing.
    pub(super) fn toggle_focus(&mut self) {
        if self.focus.timer().is_some() {
            self.stop_focus();
        } else {
            self.start_focus();
        }
    }

    pub(crate) fn stop_focus(&mut self) {
        if self.focus.timer().is_none() {
            return;
        }
        let student = self.world.student();
        self.focus.stop();
        self.focus_changed();
        self.say_focus("stop", &[], student);
    }

    pub(crate) fn skip_rest(&mut self) {
        self.focus.skip_rest();
        self.focus_changed();
    }

    pub(crate) fn set_focus_plan(&mut self, plan: Minutes) -> AppResult<Value> {
        self.focus.set_plan(plan)?;
        Ok(self.focus_state())
    }

    pub(crate) fn place_decoration(&mut self, key: &str) -> AppResult<Value> {
        self.focus.place(key)?;
        self.redraw_soon();
        Ok(self.focus_state())
    }

    pub(crate) fn focus_state(&self) -> Value {
        self.focus.json(&today())
    }

    /// The session started, changed phase or ended: the pets, Quiet, the tray and Settings follow.
    fn focus_changed(&mut self) {
        self.seat_student();
        self.apply_quiet();
        self.actions.set_focusing(self.focus.timer().is_some());
        self.ipc.event(FOCUS_CHANGED, self.focus_state(), Some("settings"));
        self.redraw_soon();
    }

    /// Tells the pets whether there is a clock, whether one of them should study beside it, and how much room it takes.
    fn seat_student(&mut self) {
        let (session, working) = (self.focus.timer().is_some(), self.focus_working());
        self.world.set_study_room(study_corner::room(&self.focus.placed()));
        let before = (self.world.study.is_some(), self.world.seats_pet(Corner::Study));
        self.world.set_study(session, working);
        // They may all be asleep, with the drawing loop stopped.
        if before != (session, working) {
            self.wake();
        }
    }

    fn study_place(&self) -> Option<(StudyPlace, f64)> {
        self.world
            .study
            .map(|place| (place, study_corner::room(&self.focus.placed())))
    }

    /// The user is working now: the pets keep quiet and one of them studies.
    pub(super) fn focus_working(&self) -> bool {
        self.focus.timer().is_some_and(|timer| timer.working())
    }

    /// The pet that studied (`student`) tells what the clock brought.
    fn tell_focus(&mut self, news: News, round: u32, student: Option<u32>) {
        let lang = self.world.lang;
        let piece = (news.piece).map(|piece| lang.t(&format!("focus.pieces.{}", piece.name())));
        let kind = match (news.change, &piece) {
            (Change::Rest, Some(_)) => "restPiece",
            (Change::Rest, None) => "rest",
            (Change::Work, _) => "work",
            (Change::Finished, Some(_)) => "finishedPiece",
            (Change::Finished, None) => "finished",
            (Change::Slept, _) => "slept",
        };
        let minutes = self.focus.timer().map_or(0, |timer| timer.plan.rest).to_string();
        let round = (round + 1).to_string();
        let values = [
            ("minutes", minutes.as_str()),
            ("round", round.as_str()),
            ("piece", piece.as_deref().unwrap_or_default()),
        ];
        self.say_focus(kind, &values, student);
    }

    /// One of the lines `pet.focus.<kind>`, said by `student` or else by the pet that answers the user.
    pub(super) fn say_focus(&mut self, kind: &str, values: &[(&str, &str)], student: Option<u32>) {
        let lines = self.world.lang.list(&format!("pet.focus.{kind}"));
        let Some(mut line) = lines
            .get((random() * lines.len() as f64) as usize % lines.len().max(1))
            .cloned()
        else {
            return;
        };
        for (name, value) in values {
            line = line.replace(&format!("{{{name}}}"), value);
        }
        match student.and_then(|uid| self.world.index_of(uid)) {
            Some(i) => {
                self.world.pets[i].say(line, t::SPEECH_TIME + 1.0);
                self.wake();
            }
            None => self.say_and_hop(&line),
        }
    }

    /// The clock to draw now, `None` once it has faded out.
    pub(super) fn study_view(&mut self, now: f64) -> Option<study_corner::View> {
        if self.study.fade <= 0.0 {
            return None;
        }
        if let Some(timer) = self.focus.timer() {
            (self.study.working, self.study.left) = (timer.working(), timer.left);
        }
        // On its way out it stays as it was.
        let place = self.study_place();
        if place.is_some() && place == self.study.place {
            let student = self.world.student().and_then(|uid| self.world.index_of(uid));
            let width = student.map_or(60.0 * self.size, |i| self.world.pets[i].width);
            self.study.area = Some(self.world.study_layout(width));
            self.study.placed = self.focus.placed();
        }
        let area = self.study.area?;
        let inside = self.cursor.map(|c| Point { x: c.x, y: c.y }).is_some_and(|point| {
            study_corner::over(&area, point) && !self.study_stop.hit(point) && !self.study_skip.hit(point)
        });
        Some(study_corner::View {
            area,
            fade: self.study.fade * hover_fade(&mut self.study.hover, inside, HOVER_ALPHA),
            working: self.study.working,
            left: self.study.left,
            placed: self.study.placed,
            now,
        })
    }

    /// Centers of the buttons above the clock: the one that ends the session and, during a rest, the one that goes on with
    /// the next round. They show while the cursor is over the clock.
    pub(super) fn study_buttons_at(&self) -> (Option<Point>, Option<Point>) {
        let hovered = self
            .cursor
            .filter(|c| !c.pass_through)
            .map(|c| Point { x: c.x, y: c.y })
            .zip(self.study.area)
            .is_some_and(|(point, area)| {
                study_corner::over(&area, point) || self.study_stop.hit(point) || self.study_skip.hit(point)
            });
        let timer = self.focus.timer().filter(|_| hovered && !self.hidden && !self.paused);
        let (Some(timer), Some(area)) = (timer, self.study.area) else {
            return (None, None);
        };
        let (stop, skip) = study_corner::button_spots(&area);
        (Some(stop), (!timer.working()).then_some(skip))
    }

    /// The cursor is on a button of the clock (the overlay takes the mouse there).
    pub(super) fn over_study_button(&self) -> bool {
        self.cursor.filter(|c| !c.pass_through).is_some_and(|c| {
            let point = Point { x: c.x, y: c.y };
            self.study_stop.hit(point) || self.study_skip.hit(point)
        })
    }

    /// Lights up the button under the cursor.
    pub(super) fn update_study_buttons(&mut self) {
        let cursor = self
            .cursor
            .filter(|c| !c.pass_through)
            .map(|c| Point { x: c.x, y: c.y });
        let mut changed = false;
        for button in [&mut self.study_stop, &mut self.study_skip] {
            let hot = cursor.is_some_and(|point| button.hit(point));
            changed |= button.set_hot(hot);
        }
        if changed {
            self.redraw_soon();
        }
    }
}
