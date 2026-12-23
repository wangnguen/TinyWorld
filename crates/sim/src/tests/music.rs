//! Góc nghe nhạc: góc mở thì một con ra ngồi nghe quay mặt vào máy phát nhạc, không nói chuyện; góc tắt, bị kéo đi
//! thì đứng dậy; góc câu cá đang dùng thì góc nhạc nằm bên phải.

use super::*;
use crate::music::PLAYER_ROOM;

fn listening(world: &World) -> bool {
    world.pets.iter().any(|p| p.music && p.state() == PetState::Idle)
}

fn music_world(seed: u64, xs: &[f64]) -> World {
    let mut world = group(xs, seed, BOUNDS);
    world.music_on = true;
    world
}

#[test]
fn goc_mo_thi_mot_con_ra_ngoi_nghe() {
    let mut world = music_world(1, &[300.0, 600.0]);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening), "không ai ra góc nhạc");
    let pet = world.pets.iter().find(|p| p.music).unwrap();
    let side = world.music_side;
    let spot = if side > 0 {
        BOUNDS.right - PLAYER_ROOM - 30.0
    } else {
        BOUNDS.left + PLAYER_ROOM + 30.0
    };
    assert_eq!(pet.x, spot);
    assert_eq!(pet.y, BOUNDS.floor);
    assert_eq!(pet.facing, side);
    assert_eq!(world.pets.iter().filter(|p| p.music).count(), 1);
    // Ngồi nghe lâu vẫn ngồi.
    run(&mut world, 120.0);
    assert!(listening(&world));
}

#[test]
fn con_dang_nghe_khong_noi_chuyen() {
    let mut world = music_world(2, &[500.0]);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    run(&mut world, 200.0);
    assert!(!world.chat(0, "chào"));
    assert!(world.pets[0].speech.is_none());
}

#[test]
fn goc_tat_thi_dung_day() {
    let mut world = music_world(3, &[500.0]);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    world.set_music(false);
    assert!(!world.pets[0].music);
    assert!(run_until(&mut world, 30.0, |w| w.pets[0].state() != PetState::Idle));
    assert!(world.listener().is_none());
}

#[test]
fn chi_co_mot_con_dang_chat_van_ra_nghe_va_giu_khung_chat() {
    let mut world = music_world(11, &[500.0]);
    world.pet(0).listen(1);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    assert_eq!(world.pets[0].listening, Some(1));
    world.set_music(false);
    run(&mut world, 10.0);
    assert_eq!(world.pets[0].state(), PetState::Idle);
    assert_eq!(world.pets[0].facing, 1);
}

#[test]
fn uu_tien_con_ranh_nhung_goi_dich_danh_thi_con_dang_chat_di() {
    let mut world = music_world(12, &[500.0, 600.0]);
    let uid = world.pets[0].uid();
    world.pet(0).listen(1);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    assert!(world.pets[1].music);
    assert!(world.call_music(uid));
    assert!(run_until(&mut world, 3.0, |w| matches!(
        w.pets[0].state(),
        PetState::Walk | PetState::Run
    )));
    world.pet(0).listen(-1);
    assert!(run_until(&mut world, 30.0, |w| w.pets[0].music));
    assert_eq!(world.listener(), Some(uid));
}

#[test]
fn nghe_nhac_giu_huong_va_tro_lai_idle_sau_khi_bam() {
    let mut world = music_world(9, &[500.0]);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    let side = world.music_side;
    let x = world.pets[0].x;
    world.move_cursor(x - 50.0 * f64::from(side), BOUNDS.floor - 30.0);
    run(&mut world, 5.0);
    assert_eq!(world.pets[0].facing, side);
    world.pet(0).poke();
    assert_eq!(world.pets[0].state(), PetState::React);
    assert!(run_until(&mut world, 3.0, listening));
    assert_eq!(world.pets[0].x, x);
}

#[test]
fn tat_trong_cai_dat_thi_khong_ai_ra() {
    let mut world = group(&[500.0], 4, BOUNDS);
    world.set_music(true);
    assert!(!run_until(&mut world, 30.0, listening));
    assert!(world.listener().is_none());
}

#[test]
fn bi_keo_di_thi_cho_mot_luc_moi_goi_lai() {
    let mut world = music_world(5, &[500.0]);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    let mut pet = world.pet(0);
    pet.grab();
    pet.drag_to(400.0, 300.0);
    pet.release(0.0, 0.0);
    run(&mut world, 1.0);
    assert!(world.listener().is_none());
    assert!(!run_until(&mut world, 20.0, listening));
    assert!(run_until(&mut world, 40.0, listening));
}

#[test]
fn dang_cau_ca_thi_goc_nhac_ben_phai() {
    let mut world = music_world(6, &[200.0, 700.0]);
    world.set_fishing(true);
    world.request_fishing();
    for seed in 0..8 {
        world.rng = crate::rng::Rng::new(seed);
        world.set_music(true);
        assert_eq!(world.music_side, 1);
        world.set_music(false);
    }
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    let listener = world.pets.iter().find(|p| p.music).unwrap();
    assert!(!listener.fishing);
    assert!(listener.x > 800.0);
}

#[test]
fn a_listening_pet_goes_fishing_when_called() {
    let mut world = music_world(13, &[500.0]);
    world.set_fishing(true);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    world.request_fishing();
    assert!(!world.pets[0].music);
    assert!(run_until(&mut world, 30.0, |w| w.pets[0].fishing));
    assert!(world.listener().is_none());
    // Back to the music once the fishing is over.
    world.end_fishing();
    assert!(run_until(&mut world, 60.0, listening));
}

#[test]
fn bam_nut_nghe_nhac_thi_dung_con_do_ra_nghe() {
    let mut world = music_world(7, &[300.0, 600.0]);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    let first = world.listener().unwrap();
    let other = world.pets.iter().map(|p| p.uid()).find(|&uid| uid != first).unwrap();
    assert!(world.call_music(other));
    let i = world.index_of(first).unwrap();
    assert!(!world.pets[i].music, "con đang nghe đứng dậy nhường chỗ");
    assert!(run_until(&mut world, 30.0, |w| w.listener() == Some(other) && listening(w)));
    assert_eq!(world.pets.iter().filter(|p| p.music).count(), 1);
}

#[test]
fn goc_chua_mo_thi_nut_nghe_nhac_khong_goi_ai() {
    let mut world = music_world(8, &[500.0]);
    let uid = world.pets[0].uid();
    assert!(!world.call_music(uid));
    assert!(world.listener().is_none());
}

#[test]
fn doi_do_khi_bam_phong_va_mo_lai() {
    use crate::music::Props;
    let mut world = music_world(9, &[300.0]);
    world.set_music(true);
    assert!(run_until(&mut world, 30.0, listening));
    let listener = world.listener();
    let side = world.music_side;
    let mut previous = Props::pick(world.music_seed);
    for i in 0..100 {
        if i < 50 {
            world.shuffle_music();
            assert_eq!(world.listener(), listener);
            assert_eq!(world.music_side, side);
            assert!(listening(&world));
        } else {
            world.set_music(false);
            world.set_music(true);
        }
        let current = Props::pick(world.music_seed);
        assert_ne!(previous.player, current.player);
        assert_ne!(previous.speaker, current.speaker);
        assert_ne!(previous.rug, current.rug);
        let seed = world.music_seed;
        world.set_music(true);
        assert_eq!(world.music_seed, seed);
        previous = current;
    }
}
