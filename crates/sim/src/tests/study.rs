//! The clock of a focus session: a pet studies beside it while the user works and is free during the rests. It keeps out
//! of the way of the pond and the music corner, which has a pet of its own.

use super::*;
use crate::focus::{CLOCK_ROOM, PET_SIDE};
use crate::world::{FishCall, StudyPlace};

fn studying(world: &World) -> bool {
    sits(world, world.student())
}

fn listening(world: &World) -> bool {
    sits(world, world.listener())
}

fn sits(world: &World, uid: Option<u32>) -> bool {
    uid.and_then(|uid| world.index_of(uid))
        .is_some_and(|i| world.pets[i].music && world.pets[i].state() == PetState::Idle)
}

fn place(world: &World) -> StudyPlace {
    world.study.expect("no session")
}

/// The music corner is off in Settings: studying does not depend on it.
fn study_world(seed: u64, xs: &[f64]) -> World {
    let mut world = group(xs, seed, BOUNDS);
    world.music_on = false;
    world
}

#[test]
fn a_pet_studies_with_the_music_corner_turned_off() {
    let mut world = study_world(1, &[300.0, 600.0]);
    world.set_study(true, true);
    assert!(run_until(&mut world, 30.0, studying), "no pet came to study");
    let i = world.index_of(world.student().unwrap()).unwrap();
    let spot = BOUNDS.right - CLOCK_ROOM - world.pets[i].width * PET_SIDE;
    assert_eq!(world.pets[i].x, spot.round());
    assert_eq!(world.pets[i].facing, 1);
    run(&mut world, 120.0);
    assert!(studying(&world));
    world.set_study(false, false);
    assert!(world.student().is_none() && world.pets.iter().all(|p| !p.music));
}

#[test]
fn the_clock_stays_over_the_rests_and_the_pet_is_free() {
    for seed in 0..12 {
        let mut world = study_world(seed, &[500.0]);
        world.set_study(true, true);
        let before = place(&world);
        assert!(run_until(&mut world, 30.0, studying));
        for _ in 0..4 {
            world.set_study(true, false);
            run(&mut world, 20.0);
            assert!(world.student().is_none(), "a pet studied during the rest");
            world.set_study(true, true);
            assert_eq!(place(&world), before);
            assert!(run_until(&mut world, 30.0, studying));
        }
    }
}

#[test]
fn one_pet_studies_while_another_listens() {
    for side in [-1, 1] {
        let mut world = study_world(5, &[300.0, 700.0]);
        world.music_on = true;
        world.set_music_side(side);
        world.set_music(true);
        assert!(run_until(&mut world, 30.0, listening));
        let listener = world.listener();
        world.set_study(true, true);
        assert!(run_until(&mut world, 30.0, studying));
        assert_eq!(world.listener(), listener, "the listener was sent away");
        assert!(listening(&world));
        assert_eq!(
            (world.music_side, place(&world).side, place(&world).shift),
            (side, -side, 0.0)
        );
        // The other pet is not called over to the music while it studies.
        assert!(!world.call_music(world.student().unwrap()));
    }
}

#[test]
fn an_only_pet_studies_first_and_listens_during_the_rest() {
    let mut world = study_world(6, &[500.0]);
    world.music_on = true;
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    world.set_study(true, true);
    assert!(run_until(&mut world, 30.0, studying));
    assert!(world.listener().is_none());
    world.set_study(true, false);
    assert!(
        run_until(&mut world, 60.0, listening),
        "the pet did not go back to the music"
    );
}

#[test]
fn music_opens_away_from_the_clock() {
    for seed in 0..12 {
        let mut world = study_world(seed, &[300.0, 700.0]);
        world.music_on = true;
        world.set_study(true, true);
        world.set_music(true);
        assert_eq!((world.music_side, place(&world).side), (-1, 1));
    }
}

#[test]
fn with_both_ends_taken_the_clock_stands_beside_the_music() {
    let mut world = study_world(3, &[300.0, 700.0, 900.0]);
    world.music_on = true;
    world.fishing = true;
    world.set_music(true);
    world.set_study(true, true);
    world.request_fishing();
    run(&mut world, 1.0);
    let music = world.music_layout(60.0);
    assert_eq!((world.music_side, place(&world).side), (1, 1));
    assert_eq!(world.study_layout(60.0).right, music.left);
    assert!(run_until(&mut world, 60.0, |w| studying(w) && listening(w)));
    // The music is over: the clock moves up to the edge and its pet follows.
    world.set_music(false);
    assert_eq!(place(&world).shift, 0.0);
    assert!(run_until(&mut world, 60.0, studying));
}

#[test]
fn something_new_beside_the_clock_makes_the_pet_step_aside() {
    let mut world = study_world(7, &[300.0, 600.0]);
    world.set_study(true, true);
    assert!(run_until(&mut world, 30.0, studying));
    let student = world.student();
    world.set_study_room(CLOCK_ROOM + 40.0);
    assert!(run_until(&mut world, 30.0, studying));
    assert_eq!(world.student(), student);
    let i = world.index_of(student.unwrap()).unwrap();
    let spot = BOUNDS.right - CLOCK_ROOM - 40.0 - world.pets[i].width * PET_SIDE;
    assert_eq!(world.pets[i].x, spot.round());
}

#[test]
fn an_only_pet_leaves_the_pond_to_study() {
    let mut world = study_world(4, &[500.0]);
    world.fishing = true;
    world.request_fishing();
    assert!(run_until(&mut world, 60.0, |w| w.pets[0].fishing));
    world.set_study(true, true);
    assert!(run_until(&mut world, 60.0, studying), "the pet kept fishing");
    assert!(world.fisher().is_none());
}

#[test]
fn the_pet_that_studies_does_not_go_fishing() {
    let mut world = study_world(4, &[500.0]);
    world.fishing = true;
    world.set_study(true, true);
    assert_eq!(world.request_fishing(), FishCall::Studying(0));
    assert!(run_until(&mut world, 30.0, studying));
    assert_eq!(world.request_fishing(), FishCall::Studying(0));
    assert!(studying(&world) && world.fisher().is_none());
    world.set_study(true, false);
    assert_eq!(world.request_fishing(), FishCall::Going(0));
}

#[test]
fn another_pet_fishes_while_one_studies() {
    let mut world = study_world(5, &[300.0, 700.0]);
    world.fishing = true;
    world.set_study(true, true);
    assert!(run_until(&mut world, 30.0, studying));
    let student = world.student();
    // Also when it is asleep and has to be woken up.
    let other = world.pets.iter().position(|p| Some(p.uid()) != student).unwrap();
    world.pets[other].in_bed = true;
    assert!(run_until(&mut world, 60.0, |w| w.pets[other].state() == PetState::Sleep));
    assert_eq!(world.request_fishing(), FishCall::Going(other));
    assert!(run_until(&mut world, 60.0, |w| w.pets[other].fishing));
    assert_eq!(world.student(), student);
}
