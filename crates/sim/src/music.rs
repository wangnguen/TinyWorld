//! Music corner: when it opens and closes, and how it fades. By default it opens only when it is called with the music
//! button beside a pet (`Corner::summon`). With `Show::Auto` it also opens by itself after `SHOW_AFTER` seconds of music
//! (`tinyworld_backend::media`). It closes after `HIDE_AFTER` seconds of silence or from its panel (`Corner::dismiss`).
//! The corner sits at the left or right end of the ground (`layout`): the player by the screen edge, then the pet facing
//! it, then the big speaker. Rules only, no drawing.

use super::pet::Facing;

/// Nhạc phát liền chừng này giây thì góc hiện (video ngắn, âm báo không làm góc bật lên).
pub const SHOW_AFTER: f64 = 20.0;
/// Dừng (hay không có gì phát) chừng này giây thì góc tắt.
pub const HIDE_AFTER: f64 = 60.0;
/// Ngắt quãng ngắn hơn chừng này (chuyển bài, quảng cáo, mạng chậm) vẫn tính là phát liền.
pub const GAP: f64 = 5.0;
/// Hiện dần, mờ dần trong chừng này giây.
pub const FADE_TIME: f64 = 1.0;
/// Bề ngang cả góc (px, pet cỡ 100%), tính từ mép màn hình.
pub const WIDTH: f64 = 180.0;
/// Từ mép màn hình tới sát mặt pet: chỗ cho máy phát nhạc và kệ (px, pet cỡ 100%).
pub const PLAYER_ROOM: f64 = 62.0;

/// Chỗ của góc nhạc trên mặt đất (CSS pixel của overlay).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    /// Góc nằm sát mép nào: -1 trái, 1 phải.
    pub side: Facing,
    pub left: f64,
    pub right: f64,
    pub floor: f64,
    /// Cỡ pet (Cài đặt, 0.5–2): cả góc to nhỏ theo.
    pub scale: f64,
    /// Chỗ chân pet ngồi.
    pub spot: f64,
}

impl Area {
    /// Pet ngồi quay mặt về phía máy phát nhạc (ra mép màn hình).
    pub fn facing(&self) -> Facing {
        self.side
    }
}

/// Máy phát nhạc của góc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Player {
    Boombox,
    Turntable,
    Radio,
}

/// Loa to đứng phía trong, cạnh pet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
    /// Loa thùng đứng.
    Tower,
    /// Loa chồng kiểu ampli.
    Stack,
    /// Loa sân khấu trên chân.
    Pa,
}

/// Đồ trong góc, bốc lại mỗi lần góc mở (`Props::pick`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Props {
    pub player: Player,
    pub speaker: Speaker,
    /// Kiểu thảm (`0..RUGS`).
    pub rug: u8,
}

/// Số kiểu thảm (màu, hoa văn) phần vẽ có.
pub const RUGS: u8 = 3;

impl Props {
    /// Bốc đồ theo `seed` (mỗi lần mở góc một số).
    pub fn pick(seed: u64) -> Self {
        let n = |salt: u64| hash(seed, salt);
        Self {
            player: [Player::Boombox, Player::Turntable, Player::Radio][(n(1) % 3) as usize],
            speaker: [Speaker::Tower, Speaker::Stack, Speaker::Pa][(n(2) % 3) as usize],
            rug: (n(5) % u64::from(RUGS)) as u8,
        }
    }
}

/// Hiệu ứng nền của góc (ngoài nốt nhạc bay từ máy, lúc nào đang phát cũng có).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    Fireflies,
    Petals,
    Bubbles,
    Sparkles,
    Leaves,
    Snow,
}

impl Effect {
    pub const ALL: [Effect; 6] = [
        Effect::Fireflies,
        Effect::Petals,
        Effect::Bubbles,
        Effect::Sparkles,
        Effect::Leaves,
        Effect::Snow,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Effect::Fireflies => "fireflies",
            Effect::Petals => "petals",
            Effect::Bubbles => "bubbles",
            Effect::Sparkles => "sparkles",
            Effect::Leaves => "leaves",
            Effect::Snow => "snow",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.key() == key)
    }
}

/// Mỗi chừng này giây đổi một kiểu hiệu ứng.
pub const EFFECT_SLOT: i64 = 300;
/// Muối của hàm băm lịch hiệu ứng: đổi số này là đổi cả lịch.
const EFFECT_SALT: u64 = 0x6d75_7369;

/// Hiệu ứng nền lúc `unix_seconds`: lịch riêng của góc nhạc (không theo trời, giờ thật), `EFFECT_SLOT` giây một kiểu,
/// bốc bằng hàm băm cố định nên máy nào cũng cùng lịch. Mỗi khối `Effect::ALL.len()` quãng là một hoán vị của mọi kiểu
/// (kiểu nào cũng ra đều), đầu khối trùng cuối khối trước thì đổi hai kiểu đầu: hai quãng liền nhau không trùng kiểu.
pub fn effect_at(unix_seconds: i64) -> Effect {
    let n = Effect::ALL.len() as i64;
    let slot = unix_seconds.div_euclid(EFFECT_SLOT);
    let (block, pos) = (slot.div_euclid(n), slot.rem_euclid(n) as usize);
    let mut order = shuffled(block);
    if order[0] == shuffled(block - 1)[Effect::ALL.len() - 1] {
        order.swap(0, 1);
    }
    order[pos]
}

/// Hoán vị các kiểu hiệu ứng của khối `block` (Fisher–Yates bằng hàm băm).
fn shuffled(block: i64) -> [Effect; 6] {
    let mut order = Effect::ALL;
    for i in (1..order.len()).rev() {
        let j = (hash(block as u64, EFFECT_SALT + i as u64) % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order
}

/// Băm hai số (splitmix64): dùng cho mọi thứ "ngẫu nhiên cố định" của góc nhạc.
pub fn hash(a: u64, b: u64) -> u64 {
    let mut z = a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_add(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Góc nhạc sát mép `side` của mặt đất `[left, right]` ở `floor`, cho pet rộng `width`, cỡ `scale`.
pub fn layout(side: Facing, left: f64, right: f64, floor: f64, width: f64, scale: f64) -> Area {
    let span = (WIDTH * scale).min(right - left);
    let room = PLAYER_ROOM * scale + width / 2.0;
    if side < 0 {
        Area {
            side,
            left,
            right: left + span,
            floor,
            scale,
            spot: left + room,
        }
    } else {
        Area {
            side,
            left: right - span,
            right,
            floor,
            scale,
            spot: right - room,
        }
    }
}

/// Lịch sử mức đỉnh của app phát nhạc. Mỗi cột là một mẫu theo thời gian, không phải dải tần.
#[derive(Clone, Copy, Default)]
pub struct Rhythm {
    pub bars: [f32; 12],
    /// Đồng hồ chuyển động độc lập với âm lượng. Đổi tốc độ không làm hạt nhảy vị trí.
    pub flight_time: f64,
    pub pulse: f32,
    pub wave: f32,
    pub color: usize,
    average: f32,
    previous: f32,
    last: Option<f64>,
    last_hit: Option<f64>,
    sample_time: f32,
}

impl Rhythm {
    pub fn update(&mut self, now: f64, peak: f32, playing: bool, speed: f64) {
        let elapsed = self.last.replace(now).map_or(0.0, |last| (now - last).max(0.0));
        self.flight_time += elapsed * speed;
        if !playing {
            // Hạt nền vẫn bay trong lúc dừng nhạc.
            *self = Self {
                last: Some(now),
                flight_time: self.flight_time,
                ..Self::default()
            };
            return;
        }
        let dt = elapsed.min(0.5) as f32;
        let level = peak.clamp(0.0, 1.0);
        // Chỉ kích hoạt khi âm lượng tăng đột ngột so với nền gần đây. Giãn các lần bật sáng.
        if level > self.average * 1.12 + 0.025
            && level - self.previous > 0.035
            && self.last_hit.is_none_or(|last| now - last >= 0.20)
        {
            self.last_hit = Some(now);
            self.color = (self.color + 1) % 4;
        }
        self.average += (level - self.average) * (1.0 - (-dt * 3.0).exp());
        let age = self.last_hit.map_or(1.0, |last| (now - last) as f32);
        self.pulse = (-age * 7.0).exp();
        self.wave = (age / 0.48).clamp(0.0, 1.0);
        self.sample_time += dt;
        while self.sample_time >= 0.05 {
            self.sample_time -= 0.05;
            self.bars.rotate_right(1);
            // Một khung 15 fps có thể đi qua hai mốc lấy mẫu. Nội suy thay vì chèn cột rỗng.
            let fraction = (self.sample_time / dt.max(f32::EPSILON)).clamp(0.0, 1.0);
            self.bars[0] = level + (self.previous - level) * fraction;
        }
        self.bars[0] = self.bars[0].max(level);
        self.previous = level;
    }
}

/// When the corner may be open (Settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Off,
    /// Only when it is called.
    Called,
    /// Also by itself once music has played for a while.
    Auto,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Corner {
    /// Nhạc đã phát liền bao lâu (giây).
    playing_for: f64,
    /// Nhạc đã dừng bao lâu (giây).
    silent_for: f64,
    open: bool,
    /// Closed by hand: it does not open by itself again until the music has stopped.
    dismissed: bool,
    /// 0: ẩn hẳn, 1: hiện hẳn.
    pub fade: f64,
}

impl Corner {
    /// One step of `dt` seconds; `playing` means music is playing right now.
    pub fn step(&mut self, dt: f64, playing: bool, show: Show) {
        if playing {
            self.playing_for += dt;
            self.silent_for = 0.0;
            if self.playing_for >= SHOW_AFTER && show == Show::Auto && !self.dismissed {
                self.open = true;
            }
        } else {
            self.silent_for += dt;
            if self.silent_for > GAP {
                self.playing_for = 0.0;
                self.dismissed = false;
            }
            if self.silent_for >= HIDE_AFTER {
                self.open = false;
            }
        }
        if show == Show::Off {
            self.open = false;
        }
        self.fade = if self.open {
            (self.fade + dt / FADE_TIME).min(1.0)
        } else {
            (self.fade - dt / FADE_TIME).max(0.0)
        };
    }

    /// Opens right away without waiting for `SHOW_AFTER`. Without music it still closes after `HIDE_AFTER`.
    pub fn summon(&mut self) {
        self.open = true;
        self.dismissed = false;
        self.playing_for = self.playing_for.max(SHOW_AFTER);
        self.silent_for = 0.0;
    }

    /// Closes the corner while the music goes on.
    pub fn dismiss(&mut self) {
        self.open = false;
        self.dismissed = true;
    }

    /// Góc đang mở (có thể đang hiện dần).
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Còn thấy trên màn hình (kể cả lúc đang mờ dần).
    pub fn visible(&self) -> bool {
        self.fade > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 30.0;

    fn run(corner: &mut Corner, seconds: f64, playing: bool, show: Show) {
        for _ in 0..(seconds / DT).round() as usize {
            corner.step(DT, playing, show);
        }
    }

    #[test]
    fn flight_speed_depends_on_elapsed_time_not_volume_or_frame_rate() {
        for fps in [15, 30, 60] {
            for speed in [0.5, 1.0, 1.5, 2.0] {
                let mut rhythm = Rhythm::default();
                for frame in 0..=fps * 4 {
                    rhythm.update(frame as f64 / fps as f64, (frame % 2) as f32, true, speed);
                }
                assert!((rhythm.flight_time - 4.0 * speed).abs() < 1e-8);
                rhythm.update(4.25, 0.0, true, 2.0);
                assert!((rhythm.flight_time - 4.0 * speed - 0.5).abs() < 1e-8);
            }
        }
    }

    #[test]
    fn steady_music_has_no_empty_bars_at_low_frame_rates() {
        let mut rhythm = Rhythm::default();
        for frame in 0..20 {
            rhythm.update(f64::from(frame) / 15.0, 0.4, true, 1.0);
        }
        assert_eq!(rhythm.bars, [0.4; 12]);
    }

    #[test]
    fn music_pulses_on_rises_and_resets_on_pause() {
        let mut rhythm = Rhythm::default();
        rhythm.update(0.0, 0.0, true, 1.0);
        rhythm.update(0.1, 0.6, true, 1.0);
        assert_eq!(rhythm.pulse, 1.0);
        rhythm.update(0.2, 0.9, true, 1.0);
        assert_eq!(rhythm.color, 1);
        assert!(rhythm.pulse < 0.6 && rhythm.bars.contains(&0.6));
        rhythm.update(0.8, 0.9, true, 1.0);
        assert_eq!(rhythm.wave, 1.0);
        rhythm.update(0.9, 0.1, true, 1.0);
        rhythm.update(1.0, 0.8, true, 1.0);
        assert_eq!(rhythm.color, 2);
        rhythm.update(1.1, 0.8, false, 1.0);
        assert_eq!(rhythm.bars, [0.0; 12]);
        assert_eq!(rhythm.pulse, 0.0);
    }

    #[test]
    fn nhac_phat_lien_du_lau_moi_hien() {
        let mut corner = Corner::default();
        run(&mut corner, SHOW_AFTER - 1.0, true, Show::Auto);
        assert!(!corner.is_open() && !corner.visible());
        run(&mut corner, 1.5, true, Show::Auto);
        assert!(corner.is_open());
        run(&mut corner, FADE_TIME, true, Show::Auto);
        assert_eq!(corner.fade, 1.0);
    }

    #[test]
    fn ngat_quang_ngan_van_tinh_la_phat_lien() {
        let mut corner = Corner::default();
        run(&mut corner, 12.0, true, Show::Auto);
        run(&mut corner, GAP - 1.0, false, Show::Auto);
        run(&mut corner, 9.0, true, Show::Auto);
        assert!(corner.is_open());

        let mut corner = Corner::default();
        run(&mut corner, 12.0, true, Show::Auto);
        run(&mut corner, GAP + 1.0, false, Show::Auto);
        run(&mut corner, 9.0, true, Show::Auto);
        assert!(!corner.is_open());
    }

    #[test]
    fn dung_lau_thi_tat_va_mo_dan() {
        let mut corner = Corner::default();
        run(&mut corner, SHOW_AFTER + FADE_TIME, true, Show::Auto);
        run(&mut corner, HIDE_AFTER - 1.0, false, Show::Auto);
        assert!(corner.is_open());
        run(&mut corner, 1.5, false, Show::Auto);
        assert!(!corner.is_open() && corner.visible());
        run(&mut corner, FADE_TIME, false, Show::Auto);
        assert!(!corner.visible());
    }

    #[test]
    fn tat_trong_cai_dat_thi_khong_hien() {
        let mut corner = Corner::default();
        run(&mut corner, SHOW_AFTER + 2.0, true, Show::Off);
        assert!(!corner.is_open() && !corner.visible());
        corner.summon();
        run(&mut corner, DT, true, Show::Off);
        assert!(!corner.is_open());
    }

    #[test]
    fn opens_only_when_called_unless_set_to_auto() {
        let mut corner = Corner::default();
        run(&mut corner, SHOW_AFTER * 3.0, true, Show::Called);
        assert!(!corner.is_open());
        corner.summon();
        run(&mut corner, SHOW_AFTER * 3.0, true, Show::Called);
        assert!(corner.is_open() && corner.fade == 1.0);
        run(&mut corner, HIDE_AFTER + 1.0, false, Show::Called);
        assert!(!corner.is_open());
    }

    #[test]
    fn stays_closed_by_hand_until_the_music_stops() {
        let mut corner = Corner::default();
        run(&mut corner, SHOW_AFTER + 1.0, true, Show::Auto);
        corner.dismiss();
        run(&mut corner, SHOW_AFTER * 3.0, true, Show::Auto);
        assert!(!corner.is_open() && !corner.visible());
        // A short gap between two songs is still the same music.
        run(&mut corner, GAP - 1.0, false, Show::Auto);
        run(&mut corner, SHOW_AFTER + 1.0, true, Show::Auto);
        assert!(!corner.is_open());
        run(&mut corner, GAP + 1.0, false, Show::Auto);
        run(&mut corner, SHOW_AFTER + 1.0, true, Show::Auto);
        assert!(corner.is_open());
        corner.dismiss();
        corner.summon();
        assert!(corner.is_open());
    }

    #[test]
    fn goc_sat_mep_pet_quay_mat_ra_may() {
        let right = layout(1, 0.0, 1000.0, 700.0, 60.0, 1.0);
        assert_eq!((right.left, right.right), (820.0, 1000.0));
        assert_eq!(right.spot, 1000.0 - PLAYER_ROOM - 30.0);
        assert_eq!(right.facing(), 1);
        let left = layout(-1, 0.0, 1000.0, 700.0, 60.0, 2.0);
        assert_eq!((left.left, left.right), (0.0, WIDTH * 2.0));
        assert_eq!(left.spot, PLAYER_ROOM * 2.0 + 30.0);
        assert_eq!(left.facing(), -1);
        // Màn hình hẹp hơn góc: góc vừa đúng màn hình.
        assert_eq!(layout(1, 0.0, 100.0, 700.0, 60.0, 1.0).left, 0.0);
    }

    #[test]
    fn boc_do_ra_du_moi_kieu() {
        let (mut players, mut speakers) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        for seed in 0..200 {
            let props = Props::pick(seed);
            assert!(props.rug < RUGS);
            players.insert(props.player as u8);
            speakers.insert(props.speaker as u8);
        }
        assert_eq!((players.len(), speakers.len()), (3, 3));
        assert_eq!(Props::pick(7), Props::pick(7));
    }

    #[test]
    fn lich_hieu_ung_doi_moi_quang_khong_trung_lien() {
        let mut seen = std::collections::HashSet::new();
        for slot in 0..500i64 {
            let now = effect_at(slot * EFFECT_SLOT);
            assert_eq!(effect_at(slot * EFFECT_SLOT + EFFECT_SLOT - 1), now);
            assert_ne!(effect_at((slot + 1) * EFFECT_SLOT), now);
            seen.insert(now);
        }
        assert_eq!(seen.len(), Effect::ALL.len());
        for e in Effect::ALL {
            assert_eq!(Effect::from_key(e.key()), Some(e));
        }
    }

    #[test]
    fn giao_viec_mo_link_thi_hien_ngay() {
        let mut corner = Corner::default();
        corner.summon();
        run(&mut corner, DT, false, Show::Auto);
        assert!(corner.is_open() && corner.visible());
        run(&mut corner, HIDE_AFTER, false, Show::Auto);
        assert!(!corner.is_open());
    }
}
