//! Bedtime of the pets: when it starts to count and when it is over.

use super::App;
use crate::ambience::BEDTIME;
use std::time::Instant;

pub(super) struct Bed {
    until: Instant,
    /// `Activity::rests` when the pets went to bed; `None` while they are still up, for example because the overlay is
    /// hidden during a fullscreen game. A break taken before that does not end bedtime.
    rests: Option<u64>,
}

impl Bed {
    fn over(&self, now: Instant, rests: u64) -> bool {
        now >= self.until || self.rests.is_some_and(|then| then != rests)
    }
}

impl App {
    /// `Reminder::Bedtime` came in.
    pub(super) fn start_bed(&mut self) {
        self.bed = Some(Bed {
            until: Instant::now() + BEDTIME,
            rests: None,
        });
    }

    /// Notices when the pets were sent to bed: from then on a break ends bedtime.
    pub(super) fn follow_bed(&mut self) {
        if let Some(bed) = self.bed.as_mut().filter(|bed| bed.rests.is_none())
            && self.world.pets.iter().any(|p| p.in_bed)
        {
            bed.rests = Some(self.activity.rests());
        }
    }

    /// Bedtime is over after `BEDTIME`, or once the user has been away and is back: from then on the pets wake up on a click
    /// as usual.
    pub(super) fn check_bed(&mut self) {
        let rests = self.activity.rests();
        if self.bed.as_ref().is_some_and(|bed| bed.over(Instant::now(), rests)) {
            self.bed = None;
            self.world.leave_bed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_break_ends_bedtime_only_once_the_pets_are_in_bed() {
        let now = Instant::now();
        let mut bed = Bed {
            until: now + BEDTIME,
            rests: None,
        };
        // Still up: the user paused a fullscreen game for a while.
        assert!(!bed.over(now, 0));
        assert!(!bed.over(now, 300));
        // In bed since the game was closed.
        bed.rests = Some(300);
        assert!(!bed.over(now, 300));
        assert!(bed.over(now, 301));
        assert!(!bed.over(now + BEDTIME - Duration::from_secs(1), 300));
        assert!(bed.over(now + BEDTIME, 300));
    }
}
