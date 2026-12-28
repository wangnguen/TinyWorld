//! Focus sessions (Pomodoro): work, a short rest, work again, for as many rounds as the plan has. A clock on the ground
//! counts down, a pet studies beside it while the user works and is free during the rests. Each finished round brings a
//! decoration to put on or beside the clock. Rules only: the store is `crates/overlay/src/focus.rs`, the drawing
//! `crates/overlay/src/study_corner.rs`.

use super::music::{Area, hash};
use super::pet::Facing;

/// From the edge of the screen to the pet with nothing but the clock between them (px for pets of 100%).
pub const CLOCK_ROOM: f64 = 67.0;
/// From the middle of a pet to its side, as a share of the width of its frames. They have empty margins, and a pet should
/// stand right by the clock.
pub const PET_SIDE: f64 = 0.34;

/// The clock and what stands beside it, `room` wide from `edge` inwards, with the place for a pet of `width` after that.
/// `side` is -1 at the left end of the ground and 1 at the right one.
pub fn layout(side: Facing, edge: f64, floor: f64, room: f64, width: f64, scale: f64) -> Area {
    let inner = edge - f64::from(side) * room;
    Area {
        side,
        left: edge.min(inner),
        right: edge.max(inner),
        floor,
        scale,
        // Whole pixels keep the pet sharp.
        spot: (inner - f64::from(side) * width * PET_SIDE).round(),
    }
}

/// A step longer than this many seconds means that the computer slept: nobody was working, so the session ends.
pub const SLEPT: f64 = 120.0;

/// How long to work and to rest, in minutes, and how many times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub work: u32,
    pub rest: u32,
    pub rounds: u32,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            work: 25,
            rest: 5,
            rounds: 4,
        }
    }
}

impl Plan {
    /// The same plan with every number in the range Settings offers.
    pub fn sane(self) -> Self {
        Self {
            work: self.work.clamp(10, 90),
            rest: self.rest.clamp(1, 30),
            rounds: self.rounds.clamp(1, 8),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Work,
    Rest,
}

/// What a step of the timer brought.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// A round of work is done and the rest begins.
    Rest,
    /// The rest is over.
    Work,
    /// The last round of work is done.
    Finished,
    /// The computer slept.
    Slept,
}

/// A running session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timer {
    pub plan: Plan,
    pub phase: Phase,
    /// Seconds left in this phase.
    pub left: f64,
    /// The round of work now running or last done, from 1.
    pub round: u32,
}

impl Timer {
    pub fn new(plan: Plan) -> Self {
        Self {
            plan,
            phase: Phase::Work,
            left: f64::from(plan.work) * 60.0,
            round: 1,
        }
    }

    pub fn working(&self) -> bool {
        self.phase == Phase::Work
    }

    /// Seconds this phase takes in all.
    pub fn total(&self) -> f64 {
        60.0 * f64::from(match self.phase {
            Phase::Work => self.plan.work,
            Phase::Rest => self.plan.rest,
        })
    }

    /// Moves on by `dt` seconds. After `Finished` and `Slept` the session is over.
    pub fn step(&mut self, dt: f64) -> Option<Change> {
        if dt > SLEPT {
            return Some(Change::Slept);
        }
        self.left -= dt;
        if self.left > 0.0 {
            return None;
        }
        self.left = 0.0;
        match self.phase {
            Phase::Work if self.round >= self.plan.rounds => Some(Change::Finished),
            Phase::Work => {
                self.phase = Phase::Rest;
                self.left = self.total();
                Some(Change::Rest)
            }
            Phase::Rest => Some(self.skip_rest()),
        }
    }

    /// Starts the next round of work now.
    pub fn skip_rest(&mut self) -> Change {
        if self.phase == Phase::Rest {
            self.phase = Phase::Work;
            self.round += 1;
            self.left = self.total();
        }
        Change::Work
    }
}

/// Where a decoration goes. Each place holds one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// On the clock, at the end by the edge of the screen. It shines while the user works.
    Lamp,
    /// On the middle of the clock.
    Desk,
    /// On the clock, at the end by the pet.
    Toy,
    /// On the ground between the clock and the pet.
    Floor,
}

impl Slot {
    pub const ALL: [Slot; 4] = [Slot::Lamp, Slot::Desk, Slot::Toy, Slot::Floor];
}

/// Every decoration and its place. Each comes in `COLORS` colors.
pub const DECORATIONS: [(&str, Slot); 28] = [
    ("mushroom", Slot::Lamp),
    ("lantern", Slot::Lamp),
    ("moon", Slot::Lamp),
    ("reading", Slot::Lamp),
    ("candle", Slot::Lamp),
    ("lava", Slot::Lamp),
    ("jar", Slot::Lamp),
    ("mug", Slot::Desk),
    ("boba", Slot::Desk),
    ("cactus", Slot::Desk),
    ("fishbowl", Slot::Desk),
    ("books", Slot::Desk),
    ("hourglass", Slot::Desk),
    ("pencils", Slot::Desk),
    ("duck", Slot::Toy),
    ("kitten", Slot::Toy),
    ("teddy", Slot::Toy),
    ("snowglobe", Slot::Toy),
    ("radio", Slot::Toy),
    ("headphones", Slot::Toy),
    ("robot", Slot::Toy),
    ("plant", Slot::Floor),
    ("globe", Slot::Floor),
    ("beanbag", Slot::Floor),
    ("easel", Slot::Floor),
    ("telescope", Slot::Floor),
    ("guitar", Slot::Floor),
    ("gifts", Slot::Floor),
];
pub const COLORS: usize = 3;

/// One decoration in one color, written "plant-0".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Piece {
    /// Index into `DECORATIONS`.
    pub item: usize,
    pub color: usize,
}

impl Piece {
    pub fn all() -> impl Iterator<Item = Piece> {
        (0..DECORATIONS.len()).flat_map(|item| (0..COLORS).map(move |color| Piece { item, color }))
    }

    pub fn name(self) -> &'static str {
        DECORATIONS[self.item].0
    }

    pub fn slot(self) -> Slot {
        DECORATIONS[self.item].1
    }

    pub fn key(self) -> String {
        format!("{}-{}", self.name(), self.color)
    }

    /// Looked up on every pass of the overlay, so without writing the key of each piece to compare it.
    pub fn from_key(key: &str) -> Option<Self> {
        let (name, color) = key.rsplit_once('-')?;
        let item = DECORATIONS.iter().position(|&(known, _)| known == name)?;
        // One digit, so that "00" or "+1" is no other way to write a color.
        let color = color
            .parse()
            .ok()
            .filter(|&number| color.len() == 1 && number < COLORS)?;
        Some(Self { item, color })
    }
}

/// The decoration a finished round brings to someone who has `owned`: one that is new in any color while there are such,
/// then the other colors. `None` once they have everything.
pub fn reward(owned: &[Piece], seed: u64) -> Option<Piece> {
    let missing: Vec<Piece> = Piece::all().filter(|piece| !owned.contains(piece)).collect();
    let new: Vec<Piece> = (missing.iter().copied())
        .filter(|piece| owned.iter().all(|had| had.item != piece.item))
        .collect();
    let pool = if new.is_empty() { missing } else { new };
    let at = hash(seed, 0x666f_6375).checked_rem(pool.len() as u64)?;
    pool.get(at as usize).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Plan = Plan {
        work: 10,
        rest: 2,
        rounds: 2,
    };

    /// Steps the timer by seconds until something happens; returns it with the seconds that took.
    fn until_change(timer: &mut Timer) -> (Change, u32) {
        for second in 1..=10_000 {
            if let Some(change) = timer.step(1.0) {
                return (change, second);
            }
        }
        panic!("the timer never changed");
    }

    #[test]
    fn work_and_rest_take_turns_until_the_last_round() {
        let mut timer = Timer::new(SHORT);
        assert!(timer.working());
        assert_eq!(until_change(&mut timer), (Change::Rest, 600));
        assert!(!timer.working());
        assert_eq!((timer.round, timer.left), (1, 120.0));
        assert_eq!(until_change(&mut timer), (Change::Work, 120));
        assert_eq!((timer.round, timer.left), (2, 600.0));
        assert_eq!(until_change(&mut timer), (Change::Finished, 600));
    }

    #[test]
    fn one_round_ends_without_a_rest() {
        let mut timer = Timer::new(Plan { rounds: 1, ..SHORT });
        assert_eq!(until_change(&mut timer), (Change::Finished, 600));
    }

    #[test]
    fn a_skipped_rest_goes_on_with_the_next_round() {
        let mut timer = Timer::new(SHORT);
        until_change(&mut timer);
        timer.skip_rest();
        assert!(timer.working());
        assert_eq!((timer.round, timer.left), (2, 600.0));
        // There is nothing to skip while working.
        timer.step(5.0);
        timer.skip_rest();
        assert_eq!((timer.round, timer.left), (2, 595.0));
    }

    #[test]
    fn a_sleeping_computer_earns_nothing() {
        let mut timer = Timer::new(SHORT);
        assert_eq!(timer.step(SLEPT + 1.0), Some(Change::Slept));
        // A short hitch near the end of the round still counts.
        let mut timer = Timer::new(SHORT);
        timer.left = 1.0;
        assert_eq!(timer.step(30.0), Some(Change::Rest));
        assert_eq!(timer.left, 120.0);
    }

    #[test]
    fn plans_stay_in_range() {
        let wild = Plan {
            work: 0,
            rest: 500,
            rounds: 0,
        };
        let sane = wild.sane();
        assert_eq!((sane.work, sane.rest, sane.rounds), (10, 30, 1));
        assert_eq!(Plan::default().sane(), Plan::default());
    }

    #[test]
    fn rewards_bring_every_item_before_a_second_color_and_never_repeat() {
        for start in 0..20 {
            let mut owned = Vec::new();
            while let Some(piece) = reward(&owned, start * 1000 + owned.len() as u64) {
                assert!(!owned.contains(&piece));
                owned.push(piece);
                if owned.len() == DECORATIONS.len() {
                    let mut items: Vec<usize> = owned.iter().map(|p| p.item).collect();
                    items.sort_unstable();
                    items.dedup();
                    assert_eq!(items.len(), DECORATIONS.len());
                }
            }
            assert_eq!(owned.len(), DECORATIONS.len() * COLORS);
        }
    }

    #[test]
    fn keys_name_one_piece_each() {
        for piece in Piece::all() {
            assert_eq!(Piece::from_key(&piece.key()), Some(piece));
        }
        assert_eq!(Piece::from_key("plant-3"), None);
        assert_eq!(Piece::from_key("plant"), None);
        for wrong in [
            "", "-", "-0", "plant-", "plant-00", "plant-+1", "plant--1", "Plant-0", "chair-0",
        ] {
            assert_eq!(Piece::from_key(wrong), None, "{wrong}");
        }
        for slot in Slot::ALL {
            assert_eq!(DECORATIONS.iter().filter(|(_, s)| *s == slot).count(), 7, "{slot:?}");
        }
    }

    #[test]
    fn the_pet_stands_right_after_the_clock_on_both_sides() {
        let right = layout(1, 1000.0, 600.0, 70.0, 100.0, 1.0);
        assert_eq!((right.left, right.right, right.spot), (930.0, 1000.0, 896.0));
        let left = layout(-1, 0.0, 600.0, 70.0, 100.0, 1.0);
        assert_eq!((left.left, left.right, left.spot), (0.0, 70.0, 104.0));
        assert_eq!((right.facing(), left.facing()), (1, -1));
    }
}
