//! Files that the user holds over a pet or gave to it: it stays where it is, with no walking, no sleeping and no talk,
//! until they are gone. The work on them happens elsewhere; the pet only tells how it went.

use super::{Goal, Pet, PetMut, PetState, calm, t};

impl Pet {
    /// Has time for files, and stands on something.
    pub fn can_take_files(&self) -> bool {
        let still = calm(self.state()) || matches!(self.state(), PetState::Sleep | PetState::React | PetState::Dizzy);
        still && !self.files && !self.fishing && self.crossing.is_none()
    }

    /// The chat is open beside it or there are files: others leave it alone.
    pub(super) fn engaged(&self) -> bool {
        self.listening.is_some() || self.files
    }
}

impl PetMut<'_> {
    /// Files are on their way to it: it stands and waits, so that they find it where it was. Called again and again. One
    /// that was sent somewhere or runs away goes on, and so does one that comes in from another screen.
    pub fn wait_for_files(&mut self) {
        let sent = matches!(
            self.me().goal,
            Some(Goal::Fish { .. } | Goal::Music { .. } | Goal::TapIcon { .. } | Goal::Flee)
        );
        if sent || self.me().crossing.is_some() {
            return;
        }
        if matches!(self.me().state(), PetState::Walk | PetState::Run) && !self.me().engaged() {
            self.go(PetState::Idle);
        }
        let pet = self.p();
        if pet.state() == PetState::Idle {
            pet.planned = pet.planned.max(pet.state_time() + t::FILES_WAIT);
        }
    }

    /// Stops here until `let_files_go`.
    pub fn take_files(&mut self) {
        let pet = self.p();
        pet.files = true;
        pet.in_bed = false;
        // Like a pet that is picked up: another one, or this one later, goes back to the corner.
        pet.music = false;
        pet.hops = 0;
        pet.since_interaction = 0.0;
        // Sitting is still enough, and a hop comes to its end by itself.
        if matches!(pet.state(), PetState::Walk | PetState::Run | PetState::Sleep) {
            self.go(PetState::Idle);
        }
    }

    /// Where its feet are when it stands, also in the middle of a hop.
    pub fn ground_y(&self) -> f64 {
        self.ground().y
    }

    pub fn let_files_go(&mut self) {
        let pet = self.p();
        if std::mem::take(&mut pet.files) {
            pet.since_interaction = 0.0;
            if pet.state() == PetState::Idle {
                pet.planned = pet.state_time() + t::IDLE_TIME.0;
            }
        }
    }

    /// The work on its files is over: hops for joy, or sees stars. Not in the middle of something else.
    pub fn tell_of_files(&mut self, well: bool) {
        let pet = self.me();
        let free = matches!(pet.state(), PetState::Idle | PetState::Walk | PetState::Run);
        if !free || pet.engaged() || pet.crossing.is_some() || pet.goal.is_some() || pet.fishing || pet.music {
            return;
        }
        self.p().hops = u32::from(well);
        self.go(if well { PetState::React } else { PetState::Dizzy });
    }
}
