//! The two places at the ends of the ground where a pet sits down: the music corner, and the clock of a focus session.
//! Each has one seat of its own, so one pet can study while another listens to music. The clock gives way: it goes to the
//! end where nothing else is, or stands beside what is there.

use super::World;
use crate::focus;
use crate::math::clamp;
use crate::music::{self, Area};
use crate::pet::{Facing, Goal, PetState};

/// A pet that leaves its seat halfway (dragged off, sent to open an icon): another one is called after so many seconds.
const SEAT_WAIT: f64 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    Music,
    /// Beside the clock of a focus session, while the user works.
    Study,
}

impl Corner {
    pub const ALL: [Corner; 2] = [Corner::Study, Corner::Music];

    fn other(self) -> Self {
        match self {
            Corner::Music => Corner::Study,
            Corner::Study => Corner::Music,
        }
    }
}

/// Who sits in a corner.
#[derive(Debug, Clone, Default)]
pub(crate) struct Seat {
    /// The pet that sits there or is on its way.
    pub(crate) pet: Option<u32>,
    /// The pet that was called: it goes as soon as it is free.
    pub(crate) call: Option<u32>,
    /// Seconds until another pet is called.
    wait: f64,
}

/// Where the clock of a focus session stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StudyPlace {
    /// -1 left, 1 right.
    pub side: Facing,
    /// Distance from that end of the ground: the width of what stands there already.
    pub shift: f64,
}

impl World {
    pub(crate) fn seat(&self, corner: Corner) -> &Seat {
        &self.seats[corner as usize]
    }

    pub(crate) fn seat_mut(&mut self, corner: Corner) -> &mut Seat {
        &mut self.seats[corner as usize]
    }

    /// The pet that sits in `corner`, is on its way there or was called.
    fn holder(&self, corner: Corner) -> Option<u32> {
        let seat = self.seat(corner);
        seat.pet.or(seat.call).filter(|&uid| self.index_of(uid).is_some())
    }

    /// The pet that listens to music.
    pub fn listener(&self) -> Option<u32> {
        self.holder(Corner::Music)
    }

    /// The pet that studies with the user.
    pub fn student(&self) -> Option<u32> {
        self.holder(Corner::Study)
    }

    /// The corner in which pet `uid` sits or to which it is walking.
    pub(crate) fn corner_of(&self, uid: u32) -> Option<Corner> {
        Corner::ALL
            .into_iter()
            .find(|&corner| self.seat(corner).pet == Some(uid))
    }

    /// The corner pet `uid` was called to.
    pub(crate) fn called_to(&self, uid: u32) -> Option<Corner> {
        Corner::ALL
            .into_iter()
            .find(|&corner| self.seat(corner).call == Some(uid))
    }

    /// `corner` holds a pet now. Settings can turn off the music corner, not the clock.
    pub fn seats_pet(&self, corner: Corner) -> bool {
        match corner {
            Corner::Music => self.music_open && self.music_on,
            Corner::Study => self.study.is_some() && self.study_working,
        }
    }

    /// The area of `corner` with the place for a pet of `width`.
    pub(crate) fn corner_layout(&self, corner: Corner, width: f64) -> Area {
        match corner {
            Corner::Music => self.music_layout(width),
            Corner::Study => self.study_layout(width),
        }
    }

    /// The music corner with the place for a pet of `width`.
    pub fn music_layout(&self, width: f64) -> Area {
        let b = self.bounds();
        music::layout(self.music_side, b.left, b.right, b.floor, width, self.pond_scale)
    }

    /// The clock and what stands beside it, with the place for a pet of `width`. All of it stays on the screen.
    pub fn study_layout(&self, width: f64) -> Area {
        let b = self.bounds();
        let StudyPlace { side, shift } = self.study.unwrap_or(StudyPlace { side: 1, shift: 0.0 });
        let room = self.study_room * self.pond_scale;
        let shift = shift.min(b.right - b.left - room - width).max(0.0);
        let edge = if side < 0 { b.left + shift } else { b.right - shift };
        focus::layout(side, edge, b.floor, room, width, self.pond_scale)
    }

    /// Opens or closes the music corner. It opens at the side set in Settings, else away from the pond and the clock.
    pub fn set_music(&mut self, open: bool) {
        if open == self.music_open {
            return;
        }
        self.music_open = open;
        if open {
            self.music_side = match (self.music_pref, self.study) {
                (0, _) if self.fishing_corner_busy() => 1,
                (0, Some(study)) => -study.side,
                (0, None) => {
                    if self.rng.chance(0.5) {
                        1
                    } else {
                        -1
                    }
                }
                (pref, _) => self.side_for(pref),
            };
            self.shuffle_music();
            self.seat_mut(Corner::Music).wait = 0.0;
        } else {
            self.leave(Corner::Music);
        }
        self.place_study();
    }

    /// A focus session runs (`session`) and the user works (`working`), so a pet studies beside the clock. When the only
    /// pet that could is fishing, it stops.
    pub fn set_study(&mut self, session: bool, working: bool) {
        if !session {
            self.study = None;
        } else if self.study.is_none() {
            self.study = Some(StudyPlace { side: 1, shift: 0.0 });
            self.place_study();
        }
        let working = session && working;
        if working != self.study_working {
            self.study_working = working;
            self.leave(Corner::Study);
            self.seat_mut(Corner::Study).wait = 0.0;
        }
        if working && self.student().is_none() && self.candidate(Corner::Study).is_none() {
            self.end_fishing();
        }
    }

    /// How much room the clock and the things beside it take, for pets of 100%. The pet that studies makes room.
    pub fn set_study_room(&mut self, room: f64) {
        if room != self.study_room {
            self.study_room = room;
            self.move_student();
        }
    }

    /// Finds the end of the ground that is free for the clock. With both taken it stands beside what is narrower.
    fn place_study(&mut self) {
        let Some(old) = self.study else { return };
        let (here, there) = (self.taken(old.side), self.taken(-old.side));
        let place = if here <= there {
            StudyPlace {
                side: old.side,
                shift: here,
            }
        } else {
            StudyPlace {
                side: -old.side,
                shift: there,
            }
        };
        if place != old {
            self.study = Some(place);
            self.move_student();
        }
    }

    /// Width taken by the pond or the music corner at `side`.
    fn taken(&self, side: Facing) -> f64 {
        let b = self.bounds();
        if side < 0 && self.fishing_corner_busy() {
            let fisher = self.session.as_ref().map(|s| s.uid).or(self.fish_call);
            let width = (fisher.and_then(|uid| self.index_of(uid))).map_or(0.0, |i| self.pets[i].width);
            self.fish_layout(width).1.right - b.left
        } else if self.music_open && self.music_side == side {
            let area = self.music_layout(0.0);
            area.right - area.left
        } else {
            0.0
        }
    }

    /// The clock moved: the pet beside it walks after it.
    fn move_student(&mut self) {
        let student = self.student();
        self.leave(Corner::Study);
        if let Some(i) = student.and_then(|uid| self.index_of(uid)) {
            self.seat_mut(Corner::Study).call = student;
            self.pet(i).heed_call();
        }
    }

    /// Swaps all three things in the music corner. The room and the pet stay.
    pub fn shuffle_music(&mut self) {
        if !self.music_open {
            return;
        }
        let old = music::Props::pick(self.music_seed);
        loop {
            let seed = 1 + (self.rng.next() * 4_294_967_296.0) as u64;
            let next = music::Props::pick(seed);
            if self.music_seed == 0 || (next.player != old.player && next.speaker != old.speaker && next.rug != old.rug)
            {
                self.music_seed = seed;
                break;
            }
        }
    }

    /// The side Settings gives the music corner (-1 left, 1 right, 0 any). An open corner moves over with its pet.
    pub fn set_music_side(&mut self, pref: Facing) {
        self.music_pref = pref.signum();
        if self.music_open && self.music_pref != 0 {
            let side = self.side_for(self.music_pref);
            if side != self.music_side {
                self.music_side = side;
                self.leave(Corner::Music);
                self.place_study();
            }
        }
    }

    /// The side of the music corner when the user chose `pref`: right for now while the pond is on the left.
    fn side_for(&self, pref: Facing) -> Facing {
        if pref < 0 && self.fishing_corner_busy() {
            1
        } else {
            pref
        }
    }

    /// A pet is fishing or called to fish: the left end of the ground belongs to the pond.
    fn fishing_corner_busy(&self) -> bool {
        self.session.is_some() || self.fish_call.is_some()
    }

    /// The music button beside pet `uid`: it goes to the open music corner and the one that sat there gets up. `false` if
    /// it cannot go: the corner is closed, or the pet is dragged, fishing, studying or on its way to an icon.
    pub fn call_music(&mut self, uid: u32) -> bool {
        let Some(i) = self.index_of(uid) else {
            return false;
        };
        let pet = &self.pets[i];
        let busy = pet.state() == PetState::Dragged
            || pet.fishing
            || self.fisher() == Some(uid)
            || self.student() == Some(uid)
            || self.on_icon_task(uid);
        if !self.seats_pet(Corner::Music) || busy {
            return false;
        }
        if self.listener() != Some(uid) {
            self.call(Corner::Music, i);
        }
        true
    }

    /// Pet `i` goes to `corner` as soon as it can. Whoever is there gets up.
    fn call(&mut self, corner: Corner, i: usize) {
        let uid = self.pets[i].uid();
        if self.holder(corner.other()) == Some(uid) {
            self.leave(corner.other());
        }
        self.leave(corner);
        let seat = self.seat_mut(corner);
        seat.wait = 0.0;
        seat.call = Some(uid);
        self.pet(i).heed_call();
    }

    /// The pet in `corner` gets up. One that is still on its way stops.
    pub(crate) fn leave(&mut self, corner: Corner) {
        let seat = self.seat_mut(corner);
        seat.call = None;
        if let Some(i) = seat.pet.take().and_then(|uid| self.index_of(uid)) {
            let pet = &mut self.pets[i];
            pet.music = false;
            if matches!(pet.goal, Some(Goal::Music { .. })) {
                pet.goal = None;
                pet.planned = 0.0;
            }
        }
    }

    /// Pet `uid` has something else to do: it gives up its seat.
    pub(super) fn leave_corners(&mut self, uid: u32) {
        for corner in Corner::ALL {
            if self.holder(corner) == Some(uid) {
                self.leave(corner);
            }
        }
    }

    /// The ground or the size of the pets changed: whoever sits in a corner keeps its place there.
    pub(super) fn relayout_corners(&mut self) {
        for corner in Corner::ALL {
            let Some(i) = self.seat(corner).pet.and_then(|uid| self.index_of(uid)) else {
                continue;
            };
            if self.pets[i].music && self.pets[i].mount.is_none() {
                self.pets[i].x = self.corner_layout(corner, self.pets[i].width).spot;
            }
        }
    }

    /// The pet that should go to `corner`: not one that is fishing, called to fish or on its way to an icon. Studying goes
    /// before music, so the listener studies when there is no other pet.
    fn candidate(&self, corner: Corner) -> Option<usize> {
        let busy = [self.fisher(), self.icon_task.map(|t| t.uid)];
        let elsewhere = self.holder(corner.other());
        (self.pets.iter().enumerate())
            .filter_map(|(i, p)| {
                let rank = match p.state() {
                    PetState::Dragged => return None,
                    _ if p.files => return None,
                    _ if p.fishing || p.in_bed || busy.contains(&Some(p.uid())) => return None,
                    _ if elsewhere == Some(p.uid()) => match corner {
                        Corner::Music => return None,
                        Corner::Study => 5,
                    },
                    // A pet in a chat only goes when no other pet can.
                    _ if p.listening.is_some() => 4,
                    PetState::Sleep => 3,
                    _ if p.mount.is_some() => 2,
                    PetState::Idle | PetState::Walk | PetState::Run => 0,
                    _ => 1,
                };
                Some((rank, i))
            })
            .min()
            .map(|(_, i)| i)
    }

    pub(super) fn step_corners(&mut self, dt: f64) {
        if self.seats_pet(Corner::Music) {
            // The pond opens where the music corner is: the corner moves to the right, and back to the side the user chose
            // once the pond is gone.
            let side = if self.music_side < 0 && self.fishing_corner_busy() {
                1
            } else if self.music_pref < 0 && !self.fishing_corner_busy() {
                -1
            } else {
                self.music_side
            };
            if side != self.music_side {
                self.music_side = side;
                self.leave(Corner::Music);
            }
        }
        self.place_study();
        for corner in Corner::ALL {
            self.step_seat(corner, dt);
        }
    }

    fn step_seat(&mut self, corner: Corner, dt: f64) {
        if !self.seats_pet(corner) {
            if self.holder(corner).is_some() {
                self.leave(corner);
            }
            return;
        }
        if let Some(uid) = self.seat(corner).pet {
            let seated = self.index_of(uid).is_some_and(|i| {
                let pet = &self.pets[i];
                if matches!(pet.goal, Some(Goal::Music { .. })) {
                    return matches!(pet.state(), PetState::Walk | PetState::Run);
                }
                let spot = self.corner_layout(corner, pet.width).spot;
                pet.music
                    && pet.mount.is_none()
                    && (pet.x - spot).abs() < 2.0
                    && matches!(pet.state(), PetState::Perch | PetState::React | PetState::Idle)
            });
            if !seated {
                self.leave(corner);
                self.seat_mut(corner).wait = SEAT_WAIT;
            }
            return;
        }
        let seat = self.seat_mut(corner);
        seat.wait = (seat.wait - dt).max(0.0);
        if seat.wait > 0.0 || self.holder(corner).is_some() {
            return;
        }
        self.seat_mut(corner).call = None;
        if let Some(i) = self.candidate(corner) {
            self.call(corner, i);
        }
    }

    /// Where a pet of `width` walks to sit down in `corner`, on the ground from `from` to `to`.
    pub(crate) fn seat_x(&self, corner: Corner, width: f64, from: f64, to: f64) -> f64 {
        clamp(self.corner_layout(corner, width).spot, from, to)
    }
}
