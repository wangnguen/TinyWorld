//! Files held over a pet: it stays put, tells how the work went and goes on with its life afterwards.

use super::*;
use crate::tuning as t;

#[test]
fn a_pet_with_files_stays_where_it_is_until_they_are_gone() {
    for seed in 1..=10 {
        let mut world = group(&[500.0], seed, BOUNDS);
        world.pet(0).stroll(1, 30.0);
        run(&mut world, 0.5);
        assert!(world.pets[0].can_take_files());
        world.pet(0).take_files();
        assert!(!world.pets[0].can_take_files(), "one at a time");
        let x = world.pets[0].x;
        let seen = simulate(&mut world, t::SLEEP_AFTER + 30.0, |_, _| {});
        assert_eq!(seen, [PetState::Idle], "seed {seed}");
        assert_eq!((world.pets[0].x, world.pets[0].y), (x, BOUNDS.floor));
        world.pet(0).let_files_go();
        assert!(run_until(&mut world, 60.0, |w| w.pets[0].state() == PetState::Walk
            || w.pets[0].state() == PetState::Run));
    }
}

#[test]
fn a_pet_waits_for_files_that_come_closer() {
    let mut world = group(&[500.0], 4, BOUNDS);
    world.pet(0).stroll(1, 30.0);
    run(&mut world, 0.5);
    let x = world.pets[0].x;
    for _ in 0..200 {
        world.pet(0).wait_for_files();
        run(&mut world, 0.1);
        assert!(!matches!(world.pets[0].state(), PetState::Walk | PetState::Run));
    }
    assert!((world.pets[0].x - x).abs() < 5.0);
    assert!(world.pets[0].can_take_files());
    assert!(run_until(&mut world, 60.0, |w| w.pets[0].state() == PetState::Walk
        || w.pets[0].state() == PetState::Run));
}

#[test]
fn a_hop_or_a_nap_ends_first() {
    let mut world = group(&[500.0], 1, BOUNDS);
    world.pet(0).poke();
    run(&mut world, 0.2);
    assert!(world.pets[0].y < BOUNDS.floor);
    assert_eq!(world.pet(0).ground_y(), BOUNDS.floor);
    world.pet(0).take_files();
    run(&mut world, 2.0);
    assert_eq!((world.pets[0].state(), world.pets[0].y), (PetState::Idle, BOUNDS.floor));
}

#[test]
fn it_tells_how_the_work_went_unless_it_is_busy() {
    let mut world = group(&[500.0], 3, BOUNDS);
    world.pet(0).tell_of_files(true);
    assert_eq!(world.pets[0].state(), PetState::React);
    run(&mut world, 5.0);
    world.pet(0).take_files();
    world.pet(0).let_files_go();
    run(&mut world, t::REACT_TIME * 2.0);
    world.pet(0).tell_of_files(false);
    assert_eq!(world.pets[0].state(), PetState::Dizzy);
    run(&mut world, t::DIZZY_TIME + 0.1);
    world.pet(0).grab();
    world.pet(0).tell_of_files(true);
    assert_eq!(world.pets[0].state(), PetState::Dragged);
}

#[test]
fn nobody_sends_it_away_and_it_keeps_its_words_for_later() {
    let mut world = group(&[500.0, 560.0], 2, BOUNDS);
    world.pet(0).take_files();
    world.pets[0].say("Uống nước nha", 5.0);
    let x = world.pets[0].x;
    world.pet(0).startle();
    run(&mut world, 60.0);
    assert_eq!(world.pets[0].x, x);
    assert!(world.pets[0].speech.is_some(), "told once the files are gone");
    let sent = world.send_to_icon(1, 900.0, 100.0, true);
    assert_eq!(sent, Some(1));
    world.pet(0).let_files_go();
    run(&mut world, 6.0);
    assert!(world.pets[0].speech.is_none());
}

#[test]
fn a_flying_or_fishing_pet_takes_no_files() {
    let mut world = group(&[500.0], 1, BOUNDS);
    world.pet(0).grab();
    assert!(!world.pets[0].can_take_files());
    world.pet(0).release(0.0, -800.0);
    run(&mut world, 0.1);
    assert!(!world.pets[0].can_take_files());
}

#[test]
fn files_nearby_do_not_keep_a_pet_from_where_it_was_sent() {
    let mut world = group(&[500.0], 1, BOUNDS);
    assert_eq!(world.send_to_icon(1, 900.0, 100.0, true), Some(0));
    assert!(run_until(&mut world, 5.0, |w| w.pets[0].goal.is_some()));
    let (goal, x) = (world.pets[0].goal, world.pets[0].x);
    for _ in 0..10 {
        world.pet(0).wait_for_files();
        run(&mut world, 0.05);
    }
    assert!(world.pets[0].goal == goal && world.pets[0].x > x);
}
