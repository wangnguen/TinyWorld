//! The world while the user does anything at any moment: whatever the order, pets stay on the screen, one at most sits in
//! each corner, and nobody has two places at once.

use super::*;
use crate::Remap;
use crate::fishing::Phase;
use crate::music::hash;
use crate::snapshot::parse_world_snapshot;

/// A small screen, so that windows, pond and corner get in each other's way.
const SMALL: Bounds = Bounds {
    left: 0.0,
    right: 640.0,
    top: 0.0,
    floor: 460.0,
};

/// What the user and the app do to the world, picked by `n`. `a` and `b` are between 0 and 1.
fn act(world: &mut World, n: u64, a: f64, b: f64) {
    let bounds = world.bounds();
    let (x, y) = (a * bounds.right, b * bounds.floor);
    let i = (a * 7919.0) as usize % world.pets.len();
    match n % 22 {
        0 => drop_at(world, i, x, y, (b - 0.5) * 4000.0, (a - 0.5) * 4000.0),
        1 => world.pet(i).grab(),
        2 if world.pets[i].state() == PetState::Dragged => world.pet(i).drag_to(x, y),
        3 if world.pets[i].state() == PetState::Dragged => world.pet(i).release(0.0, 0.0),
        4 => world.pet(i).poke(),
        5 => world.set_music(a < 0.6),
        6 if b < 0.2 => world.set_study_room(60.0 + (a * 60.0).round()),
        6 => world.set_study(a < 0.7, b < 0.7),
        7 => {
            let uid = world.pets[i].uid();
            world.call_music(uid);
        }
        8 => world.set_music_side([-1, 0, 1][(b * 2.99) as usize]),
        9 | 10 => {
            world.request_fishing();
        }
        11 => {
            world.fish_pond(x);
            world.fish_click(i);
        }
        12 => world.set_windows(Vec::new(), &[]),
        13 => world.set_windows(
            vec![win(1, x - 150.0, y, 300.0, 200.0), win(2, y, x * 0.6, 220.0, 160.0)],
            &[],
        ),
        // The taskbar slides in or out.
        14 if a < 0.5 => {
            let floor = if b < 0.5 { 40.0 } else { 0.0 };
            let full = if bounds.right > SMALL.right { BOUNDS } else { SMALL };
            world.set_screen(
                Bounds {
                    floor: full.floor - floor,
                    ..full
                },
                Vec::new(),
                None,
            );
        }
        // Another resolution. The new list of windows comes right after.
        14 => {
            let same = Remap {
                scale: 1.0,
                x: 0.0,
                y: 0.0,
            };
            world.set_screen(if b < 0.5 { SMALL } else { BOUNDS }, Vec::new(), Some(same));
            world.set_windows(Vec::new(), &[]);
        }
        15 => world.set_pond_scale([0.5, 1.0, 2.0][(a * 2.99) as usize]),
        16 => {
            world.send_to_icon(n, x, y, b < 0.5);
        }
        17 if a < 0.3 => world.go_to_bed(),
        17 => world.leave_bed(),
        18 => {
            world.wake_all();
        }
        // Files dropped on a pet.
        19 if world.pets[i].can_take_files() => world.pet(i).take_files(),
        20 => world.pet(i).tell_of_files(b < 0.5),
        21 => world.pet(i).let_files_go(),
        _ => world.move_cursor(x, y),
    }
}

fn check(world: &World, what: &str) {
    for pet in &world.pets {
        assert!(
            pet.x.is_finite() && pet.y.is_finite(),
            "{what}: lost at {}, {}",
            pet.x,
            pet.y
        );
        assert!(!(pet.music && pet.fishing), "{what}: fishing in the corner");
        assert!(!pet.files || !pet.music, "{what}: files in the corner");
        assert!(
            !pet.files
                || pet.crossing.is_some()
                || !matches!(pet.state(), PetState::Walk | PetState::Run | PetState::Sleep),
            "{what}: went off with the files: {:?} {:?}",
            pet.state(),
            pet.goal
        );
        let holds = [world.listener(), world.student()].contains(&Some(pet.uid()));
        assert!(!pet.music || holds, "{what}: seated in nobody's corner");
    }
    let called: Vec<u32> = [world.fisher(), world.listener(), world.student()]
        .into_iter()
        .flatten()
        .collect();
    for (i, uid) in called.iter().enumerate() {
        assert!(!called[..i].contains(uid), "{what}: one pet called to two places");
    }
}

/// The pet is where it can be seen. One that is dragged is wherever the cursor is.
fn on_screen(world: &World, i: usize) -> bool {
    let (pet, bounds) = (&world.pets[i], world.bounds());
    pet.state() == PetState::Dragged
        || ((bounds.left - 1.0..=bounds.right + 1.0).contains(&pet.x) && pet.y <= bounds.floor + 1.0)
}

#[test]
fn any_order_of_actions_keeps_the_world_sound() {
    for seed in 0..60u64 {
        let mut world = group(&[120.0, 320.0, 520.0][..1 + seed as usize % 3], seed + 1, SMALL);
        world.fishing = true;
        world.music_on = seed % 2 == 0;
        // Steps each pet has been out of sight. After a change of screen they need a moment to walk in.
        let mut away = vec![0; world.pets.len()];
        for round in 0..400u64 {
            let n = hash(seed, round);
            let part = |salt: u64| (hash(n, salt) % 10_000) as f64 / 10_000.0;
            act(&mut world, n, part(1), part(2));
            check(&world, &format!("seed {seed} round {round} action {}", n % 22));
            for _ in 0..n % 45 {
                world.step(DT);
                let what = format!("seed {seed} round {round} after {}", n % 22);
                check(&world, &what);
                // The world notices a closed corner with its next step.
                let open = world.music_open && world.music_on || world.study.is_some();
                assert!(
                    open || world.pets.iter().all(|p| !p.music),
                    "{what}: the corner is closed"
                );
                for (i, away) in away.iter_mut().enumerate() {
                    world.occluders(i);
                    *away = if on_screen(&world, i) { 0 } else { *away + 1 };
                    assert!(
                        f64::from(*away) * DT < 12.0,
                        "{what}: {:?} is lost at {}, {}",
                        world.pets[i].state(),
                        world.pets[i].x,
                        world.pets[i].y
                    );
                }
            }
        }

        // Everything off and let go: they all come down and go about their day.
        for i in 0..world.pets.len() {
            if world.pets[i].state() == PetState::Dragged {
                world.pet(i).release(0.0, 0.0);
            }
        }
        world.set_study(false, false);
        world.set_music(false);
        world.set_fishing(false);
        world.set_windows(Vec::new(), &[]);
        world.leave_bed();
        run(&mut world, 60.0);
        assert!(
            world.listener().is_none() && world.student().is_none() && world.fisher().is_none(),
            "seed {seed}"
        );
        assert!(
            world.session.as_ref().is_none_or(|s| s.phase == Phase::End),
            "seed {seed}"
        );
        assert!(
            world.pets.iter().all(|p| !p.music && !p.fishing && p.mount.is_none()),
            "seed {seed}"
        );

        assert!((0..world.pets.len()).all(|i| on_screen(&world, i)), "seed {seed}");

        // What is saved can be read back.
        let saved = serde_json::to_value(world.snapshot()).unwrap();
        let read = parse_world_snapshot(&saved).unwrap();
        assert_eq!(read.pets.len(), world.pets.len());
    }
}
