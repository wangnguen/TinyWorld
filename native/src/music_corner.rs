//! Vẽ góc nghe nhạc (`sim::music`): một căn phòng nhỏ màu dịu (nẹp gỗ, tường giấy dán hơi trong, ốp chân tường, sàn
//! gỗ, dây đèn, cửa sổ, kệ đĩa than, poster), thảm, máy phát nhạc sát mép màn hình, loa to phía trong cạnh pet, nốt nhạc
//! bay lên từ máy lúc đang phát, hiệu ứng nền theo lịch riêng của góc (`music::effect_at`). Phòng làm nền: màu nhạt, ít
//! tương phản, không viền đen, để đồ và pet nổi lên mà góc không bắt mắt. Một lớp vẽ nằm dưới các pet, hiện dần, mờ dần
//! theo `Corner::fade`. Cả cảnh vẽ cho góc ở mép phải (máy ở bên phải); góc ở mép trái thì lật ngang, riêng hình nốt
//! nhạc, nốt trên poster không lật. Hình đồ vật ở `art.rs` (sinh từ scripts/music-art.mjs); cách vẽ xem
//! .claude/skills/music-art.

mod art;

use crate::gfx::{scale, Canvas, Color, Gfx, Layer};
use crate::sim::music::{hash, Area, Effect, Player, Props, Rhythm, Speaker};
use anyhow::Result;
use art::Art;
use std::f32::consts::TAU;
use tinyworld_backend::settings::{MusicEffects, MusicIntensity};

/// Lớp vẽ cao chừng này px trên mặt đất (pet 100%): đủ cho phòng, nốt nhạc, hiệu ứng bay trên đầu pet.
pub const ABOVE: f64 = 110.0;
/// Đồ đứng trên thảm (máy phát nhạc, pet ngồi nghe) cao hơn mặt đất chừng này px: chân nằm trên thảm, thảm lộ ra
/// phía trước chân. Loa đứng ngoài thảm thì vẫn ở mặt đất.
pub const RUG_LIFT: f64 = 2.0;
/// Tường phòng cao chừng này px trên mặt đất (đầu pet nhô lên trên), sàn gỗ dày chừng này px.
const WALL: f32 = 64.0;
const FLOOR_BAND: f32 = 5.0;
/// Đồ không lấn ra ngoài nẹp gỗ hai bên.
const FRAME_IN: f32 = 5.0;
/// Phòng: nẹp gỗ (sáng, giữa, tối), tường giấy dán (nền, sọc). Tường đục: nền màn hình lộ qua thì cả phòng trông nhoè.
const WOOD: (u32, u32, u32) = (0xbfa488, 0x9c8066, 0x846a54);
const PAPER: (u32, u32) = (0xe6dccb, 0xdacfbb);
/// Dây đèn: màu bóng (nhạt), khoảng cách giữa hai bóng.
const BULBS: [u32; 4] = [0xe8cf7a, 0xe0a0a0, 0xa4c8dc, 0xb2d2a0];
const BULB_GAP: f32 = 14.0;
const DISCO: [u32; 4] = [0xff4caf, 0x46ebff, 0xffcb42, 0x9967ff];
const HEART: &[&str] = &[" ## ## ", "#######", "#######", " ##### ", "  ###  ", "   #   "];
const STAR: &[&str] = &["  #  ", " ### ", "#####", " ### ", "  #  "];
/// Máy phát nhạc cách mép màn hình, loa cách pet chừng này px.
const EDGE_GAP: f32 = 4.0;
const SPEAKER_GAP: f32 = 4.0;
/// Viền tối chung của đồ vật (bóng của nốt nhạc).
const LINE: u32 = 0x2b2633;
/// Thảm: viền, nền, hoa văn.
const RUGS: [(u32, u32, u32); 3] = [
    (0x7e3f48, 0xa8565a, 0xd99a6c),
    (0x35626a, 0x4f8a8b, 0xa7d0c2),
    (0x8e6a32, 0xc49a48, 0xf0d79a),
];
/// Nốt nhạc: số nốt cùng bay, một vòng bay (giây), bay cao chừng này px.
const NOTES: usize = 6;
const NOTE_CYCLE: f64 = 3.2;
const NOTE_RISE: f32 = 70.0;
const NOTE_COLORS: [u32; 4] = [0xd9a93e, 0xc8669e, 0x4f9cc4, 0x76b05c];
const NOTE_SINGLE: &[&str] = &["  ## ", "  # #", "  #  ", "  #  ", "###  ", "###  "];
const NOTE_DOUBLE: &[&str] = &["  #####", "  #   #", "  #   #", "### ###", "### ###"];
/// Hạt hiệu ứng nền.
const PARTICLES: usize = 9;

/// Mái phòng (mép trên nẹp gỗ, px overlay) của góc ở `area`: bảng điều khiển nhạc đặt ngay trên đó.
pub fn roof(area: &Area) -> f64 {
    area.floor - (f64::from(WALL) + 2.0) * area.scale
}

/// Những gì cần để vẽ góc một khung.
pub struct View {
    pub area: Area,
    /// 0–1: hiện dần, mờ dần.
    pub fade: f64,
    pub props: Props,
    pub effect: Effect,
    pub effects: MusicEffects,
    pub rhythm: Rhythm,
    pub playing: bool,
    /// Độ to của nhạc (0–1, đã làm mượt).
    pub level: f32,
    /// Giây, cho chuyển động.
    pub now: f64,
    /// Bề ngang pet ngồi nghe (px overlay), để đặt loa sát cạnh pet.
    pub pet_width: f64,
}

pub struct MusicCorner {
    layer: Layer,
    shown: bool,
}

impl MusicCorner {
    pub fn new(mut layer: Layer) -> Result<Self> {
        layer.set_visible(false)?;
        Ok(Self { layer, shown: false })
    }

    /// Vẽ lại theo `view` (`None` hay đã mờ hết: ẩn). `px`: số điểm ảnh mỗi px CSS của overlay.
    pub fn update(&mut self, gfx: &Gfx, view: Option<&View>, px: f64) -> Result<()> {
        let Some(v) = view.filter(|v| v.fade > 0.0) else {
            if self.shown {
                self.shown = false;
                self.layer.set_visible(false)?;
            }
            return Ok(());
        };
        // Vẽ ở cỡ gốc rồi phóng theo cỡ pet, luôn tắt làm mịn (như góc câu cá).
        let k = v.area.scale;
        let (x0, y0) = (v.area.left, v.area.floor - ABOVE * k);
        let (w, h) = (
            ((v.area.right - v.area.left) * px).ceil() as u32,
            (ABOVE * k * px).ceil() as u32,
        );
        self.layer.resize(gfx, w.max(1), h.max(1))?;
        self.layer.move_to((x0 * px).round() as f32, (y0 * px).round() as f32)?;
        self.layer.set_opacity(v.fade as f32)?;
        if !self.shown {
            self.shown = true;
            self.layer.set_visible(true)?;
        }
        self.layer.draw(|canvas| {
            let pixel_scale = (px * k) as f32;
            canvas.transform(&scale(pixel_scale, pixel_scale));
            canvas.pixel_art(true);
            let width = ((v.area.right - v.area.left) / k) as f32;
            let actual = ((v.area.spot - x0) / k) as f32;
            let mirror = v.area.side < 0;
            let scene = Scene {
                canvas,
                v,
                width,
                floor: ABOVE as f32,
                mirror,
                pet_x: if mirror { width - actual } else { actual },
                pet_half: (v.pet_width / k / 2.0) as f32,
                t: v.now as f32,
                pixel_scale,
            };
            let done = scene.paint();
            canvas.pixel_art(false);
            done
        })
    }
}

struct Scene<'a> {
    canvas: &'a Canvas,
    v: &'a View,
    /// Bề ngang cảnh (px cỡ gốc); mặt đất ở `floor`.
    width: f32,
    floor: f32,
    /// Góc ở mép trái: mọi thứ lật ngang (toạ độ dưới đây tính cho góc ở mép phải).
    mirror: bool,
    /// Tâm pet ngồi và nửa bề ngang pet (toạ độ chưa lật).
    pet_x: f32,
    pet_half: f32,
    t: f32,
    /// Số điểm ảnh thật mỗi px của cảnh (cỡ pet × DPI).
    pixel_scale: f32,
}

impl Scene<'_> {
    fn paint(&self) -> Result<()> {
        let props = self.v.props;
        let player = player_art(props.player);
        let lift = RUG_LIFT as f32;
        let (px, py) = (
            self.width - EDGE_GAP - player.width(),
            self.floor - lift - player.height(),
        );
        let speaker = speaker_art(props.speaker);
        // Loa luôn trong nẹp gỗ (pet rộng thì loa lấn sau lưng pet một chút).
        let sx = (self.pet_x - self.pet_half - SPEAKER_GAP - speaker.0.width())
            .max(FRAME_IN)
            .round();
        let sy = self.floor - speaker.0.height();
        self.room(sx, speaker.0.width(), px, player.width())?;
        self.effect()?;
        self.rug(props.rug)?;
        self.art(speaker.0, sx, sy)?;
        self.cones(speaker.1, sx, sy)?;
        self.art(player, px, py)?;
        if props.player == Player::Turntable {
            self.record(px, py)?;
        }
        if self.v.playing {
            let center = px + player.width() / 2.0;
            if self.v.effects.notes {
                self.notes(center, py - 2.0)?;
            }
            if self.v.effects.hearts {
                self.hearts()?;
            }
            if self.v.effects.stars {
                self.shooting_stars()?;
            }
            if self.v.effects.bars {
                self.bars(center.round(), self.floor - WALL + 25.0)?;
            }
            if self.v.effects.waves {
                self.waves(sx + speaker.0.width() / 2.0, sy)?;
            }
        }
        Ok(())
    }

    /// Căn phòng sau lưng, màu dịu: nẹp gỗ hai bên và trên, tường giấy dán hơi trong có sọc nhạt, ốp gỗ chân tường, sàn
    /// gỗ, cửa sổ trên máy phát nhạc (`player_x`, rộng `player_w`), kệ đĩa than trên loa (`speaker_x`, rộng
    /// `speaker_w`), poster giữa pet và cửa sổ, dây đèn dọc mép trên.
    fn room(&self, speaker_x: f32, speaker_w: f32, player_x: f32, player_w: f32) -> Result<()> {
        let (w, f) = (self.width, self.floor);
        let top = f - WALL;
        let (light, mid, dark) = WOOD;
        let (paper, stripe) = PAPER;
        // Tường giấy dán, sọc nhạt. Pet dưới 100% thì bỏ sọc: sọc 1 px giữ một điểm ảnh thật nên dày gấp đôi, rối mắt.
        let (inner, inner_w) = (4.0, w - 8.0);
        self.rect(inner, top, inner_w, WALL - FLOOR_BAND, paper, 1.0)?;
        let mut x = inner + 4.0;
        while self.pixel_scale >= 1.0 && x < inner + inner_w {
            self.rect(x, top, 1.0, WALL - FLOOR_BAND - 14.0, stripe, 1.0)?;
            x += 8.0;
        }
        // Ốp gỗ chân tường.
        let wainscot = f - FLOOR_BAND - 14.0;
        self.rect(inner, wainscot, inner_w, 14.0, 0xc2a88e, 0.9)?;
        self.rect(inner, wainscot, inner_w, 1.0, mid, 1.0)?;
        let mut x = inner + 9.0;
        while x < inner + inner_w - 2.0 {
            self.rect(x, wainscot + 3.0, 1.0, 9.0, 0xb0957b, 1.0)?;
            x += 18.0;
        }
        // Sàn gỗ.
        self.rect(2.0, f - FLOOR_BAND, w - 4.0, FLOOR_BAND, mid, 1.0)?;
        self.rect(2.0, f - FLOOR_BAND, w - 4.0, 1.0, light, 1.0)?;
        let mut x = 10.0;
        while x < w - 4.0 {
            self.rect(x, f - FLOOR_BAND + 1.0, 1.0, FLOOR_BAND - 1.0, dark, 1.0)?;
            x += 16.0;
        }
        // Nẹp gỗ: xà trên, hai cột.
        self.rect(2.0, top - 2.0, w - 4.0, 2.0, mid, 1.0)?;
        self.rect(2.0, top - 2.0, w - 4.0, 1.0, light, 1.0)?;
        for x in [2.0, w - 4.0] {
            self.rect(x, top, 2.0, WALL - FLOOR_BAND, mid, 1.0)?;
            self.rect(x, top, 1.0, WALL - FLOOR_BAND, light, 1.0)?;
        }
        if self.v.playing && self.v.effects.lights {
            self.disco(top)?;
        }
        let window_x = (player_x + (player_w - 22.0) / 2.0).round().max(8.0);
        self.window(window_x, top + 8.0)?;
        self.shelf(speaker_x, speaker_w, top + 15.0)?;
        // Poster ở chỗ trống giữa pet và cửa sổ (không đủ chỗ thì thôi).
        let poster_x = (self.pet_x + self.pet_half + 4.0).round();
        if poster_x + 12.0 <= window_x - 3.0 {
            self.poster(poster_x, top + 10.0)?;
        }
        self.lights(top + 2.0)
    }

    /// Cửa sổ 22×16 góc trên trái ở `(x, y)`: trời đêm có trăng sao lúc hiệu ứng là đom đóm, lấp lánh, tuyết; trời xanh có
    /// mây lúc khác (theo lịch của góc, không theo giờ thật). Màu trời nhạt, khung gỗ mảnh.
    fn window(&self, x: f32, y: f32) -> Result<()> {
        let (light, mid, dark) = WOOD;
        let night = matches!(self.v.effect, Effect::Fireflies | Effect::Sparkles | Effect::Snow);
        self.rect(x, y, 22.0, 16.0, mid, 1.0)?;
        self.rect(x, y, 22.0, 1.0, light, 1.0)?;
        self.rect(
            x + 2.0,
            y + 2.0,
            18.0,
            12.0,
            if night { 0x56628c } else { 0xbcd6e8 },
            1.0,
        )?;
        if night {
            self.rect(x + 14.0, y + 4.0, 3.0, 3.0, 0xece2c0, 1.0)?;
            for (sx, sy) in [(4.0, 4.0), (8.0, 10.0), (17.0, 11.0)] {
                let twinkle = 0.5 + 0.3 * (self.t * 1.2 + sx).sin();
                self.rect(x + sx, y + sy, 1.0, 1.0, 0xf4ecd0, twinkle)?;
            }
        } else {
            self.rect(x + 4.0, y + 6.0, 6.0, 2.0, 0xf2f7fb, 1.0)?;
            self.rect(x + 5.0, y + 5.0, 3.0, 1.0, 0xf2f7fb, 1.0)?;
            self.rect(x + 13.0, y + 10.0, 5.0, 1.0, 0xe8f1f8, 1.0)?;
        }
        self.rect(x + 10.0, y + 2.0, 2.0, 12.0, mid, 1.0)?;
        self.rect(x + 2.0, y + 7.0, 18.0, 1.0, mid, 1.0)?;
        self.rect(x - 1.0, y + 14.0, 24.0, 2.0, light, 1.0)?;
        self.rect(x - 1.0, y + 15.0, 24.0, 1.0, dark, 1.0)
    }

    /// Kệ trên loa (`x`, rộng `w`): tấm ván, giá đỡ, vài đĩa than dựng đứng màu nhạt, một hộp băng cát-sét.
    fn shelf(&self, x: f32, w: f32, y: f32) -> Result<()> {
        let (left, width) = ((x - 1.0).max(FRAME_IN + 1.0), (w + 2.0).min(self.width - 12.0));
        let (light, mid, dark) = WOOD;
        const SPINES: [u32; 4] = [0xb47e78, 0x86a2b6, 0xc6ad74, 0x96ae88];
        let mut sx = left + 2.0;
        for (i, color) in SPINES.iter().enumerate() {
            if sx + 2.0 > left + width - 8.0 {
                break;
            }
            let h = if i % 2 == 1 { 7.0 } else { 8.0 };
            self.rect(sx, y - h, 2.0, h, *color, 1.0)?;
            sx += 2.0;
        }
        let case = left + width - 7.0;
        self.rect(case, y - 4.0, 5.0, 4.0, 0x8e86a3, 1.0)?;
        self.rect(case + 1.0, y - 3.0, 3.0, 2.0, 0xc6dedb, 1.0)?;
        self.rect(left, y, width, 2.0, mid, 1.0)?;
        self.rect(left, y, width, 1.0, light, 1.0)?;
        for bx in [left + 2.0, left + width - 3.0] {
            self.rect(bx, y + 2.0, 1.0, 2.0, dark, 1.0)?;
        }
        Ok(())
    }

    /// Poster nốt nhạc 12×15 góc trên trái ở `(x, y)` (toạ độ chưa lật), màu nhạt. Góc ở mép trái thì poster chỉ dời
    /// chỗ, hình nốt không lật.
    fn poster(&self, x: f32, y: f32) -> Result<()> {
        let x = if self.mirror { self.width - x - 12.0 } else { x };
        let r = |dx: f32, dy: f32, w: f32, h: f32, hex: u32| self.rect_abs(x + dx, y + dy, w, h, hex, 1.0);
        r(0.0, 0.0, 12.0, 15.0, 0x9c7a72)?;
        r(1.0, 1.0, 10.0, 13.0, 0xc49088)?;
        // Nốt móc đơn: thân, cờ, đầu nốt.
        r(6.0, 3.0, 1.0, 8.0, 0xf0e4cc)?;
        r(7.0, 4.0, 2.0, 1.0, 0xf0e4cc)?;
        r(8.0, 5.0, 1.0, 2.0, 0xf0e4cc)?;
        r(3.0, 9.0, 4.0, 3.0, 0xf0e4cc)?;
        r(5.0, 0.0, 2.0, 1.0, 0xc9a86a)
    }

    /// Chùm sáng quét chậm trên tường. Âm thanh chỉ đổi độ sáng và màu, không chớp cả phòng.
    fn disco(&self, top: f32) -> Result<()> {
        let power = self.intensity();
        let pulse = self.v.rhythm.pulse;
        self.rect(
            4.0,
            top,
            self.width - 8.0,
            WALL - FLOOR_BAND,
            0x241942,
            0.44 + 0.22 * power,
        )?;
        for i in 0..4 {
            let source = 12.0 + (1 + 3 * i) as f32 * BULB_GAP;
            let sweep = (self.t * 1.6 + i as f32 * 2.3).sin() * 21.0;
            let color = DISCO[(i + self.v.rhythm.color) % DISCO.len()];
            for step in 0..18 {
                let depth = step as f32 / 18.0;
                let x = source + sweep * depth;
                let radius = 2.0 + depth * 13.0;
                let left = (x - radius).max(4.0);
                let right = (x + radius).min(self.width - 4.0);
                let alpha = (0.26 + power * (0.22 + pulse * 0.3)) * (1.0 - 0.72 * depth);
                self.rect(left, top + 5.0 + step as f32 * 3.0, right - left, 3.0, color, alpha)?;
            }
        }
        Ok(())
    }

    /// Dây đèn dọc mép trên tường. Đèn disco có viền sáng và lõi trắng.
    fn lights(&self, y: f32) -> Result<()> {
        let (start, end) = (6.0, self.width - 6.0);
        let sag = |x: f32| y + ((x - start) / 28.0 * std::f32::consts::PI).sin().abs() * 3.0;
        // Dây không mảnh hơn một điểm ảnh thật: pet 50% thì nét 1 px rơi mất từng đoạn.
        let thick = 1.0f32.max(1.0 / self.pixel_scale);
        let mut x = start;
        while x <= end {
            self.rect(x, sag(x).round(), 1.0, thick, 0x9a8f98, 1.0)?;
            x += 1.0;
        }
        let mut i = 0;
        let mut x = start + 5.0;
        while x <= end - 2.0 {
            let lit = self.v.playing && self.v.effects.lights;
            let y = sag(x).round() + 1.0;
            if lit {
                let power = self.intensity();
                let glow = 0.6 + 0.4 * (self.t * 3.0 - i as f32).sin();
                let color = DISCO[(i + self.v.rhythm.color) % DISCO.len()];
                let alpha = 0.16 + power * (glow * 0.22 + self.v.rhythm.pulse * 0.35);
                self.rect(x - 3.0, y - 2.0, 8.0, 6.0, color, alpha)?;
                self.rect(x - 1.0, y - 1.0, 4.0, 4.0, color, 1.0)?;
                self.rect(x, y, 2.0, 2.0, 0xfff9e4, 0.65 + glow * 0.35)?;
            } else {
                self.rect(x, y, 2.0, 2.0, BULBS[i % BULBS.len()], 0.8)?;
            }
            x += BULB_GAP;
            i += 1;
        }
        Ok(())
    }

    /// Ô chữ nhật ở toạ độ chưa lật (góc ở mép trái thì lật ngang).
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, hex: u32, alpha: f32) -> Result<()> {
        let x = if self.mirror { self.width - x - w } else { x };
        self.rect_abs(x, y, w, h, hex, alpha)
    }

    /// Ô chữ nhật ở toạ độ thật của cảnh (không lật). Mép ô làm tròn theo điểm ảnh thật, ô mảnh hơn một điểm ảnh thật thì
    /// giữ một điểm ảnh: pet 50% thì nét 1 px không lúc có lúc mất, pet 75%, 150% thì các nét 1 px dày đều nhau.
    fn rect_abs(&self, x: f32, y: f32, w: f32, h: f32, hex: u32, alpha: f32) -> Result<()> {
        if w > 0.0 && h > 0.0 && alpha > 0.0 {
            let s = self.pixel_scale;
            let snap = |from: f32, size: f32| {
                let (start, end) = ((from * s).round(), ((from + size) * s).round());
                // Co mất thì lấy điểm ảnh chứa tâm ô: không thò ra ngoài ô (hàng đáy của loa không xuống dưới sàn).
                let (start, end) = if end > start {
                    (start, end)
                } else {
                    let center = ((from + size / 2.0) * s).floor();
                    (center, center + 1.0)
                };
                (start / s, (end - start) / s)
            };
            let ((x, w), (y, h)) = (snap(x, w), snap(y, h));
            self.canvas
                .fill_rect(x, y, w, h, &self.canvas.brush(Color::hex(hex, alpha.min(1.0)))?.into());
        }
        Ok(())
    }

    /// Vẽ hình `art` góc trên trái ở `(x, y)`: mỗi dải ô cùng màu trên một hàng là một ô chữ nhật.
    fn art(&self, art: &Art, x: f32, y: f32) -> Result<()> {
        for (row, line) in art.rows.iter().enumerate() {
            let cells: Vec<char> = line.chars().collect();
            let mut i = 0;
            while i < cells.len() {
                let ch = cells[i];
                let start = i;
                while i < cells.len() && cells[i] == ch {
                    i += 1;
                }
                if let Some(color) = art.color(ch) {
                    self.rect(x + start as f32, y + row as f32, (i - start) as f32, 1.0, color, 1.0)?;
                }
            }
        }
        Ok(())
    }

    /// Thảm dày 3 px từ trước mặt pet tới sát mép: viền, nền, hoa văn chấm, tua hai đầu.
    fn rug(&self, kind: u8) -> Result<()> {
        let (edge, base, light) = RUGS[usize::from(kind) % RUGS.len()];
        let left = (self.pet_x - self.pet_half - 2.0).round().max(FRAME_IN);
        let right = self.width - FRAME_IN + 1.0;
        let y = self.floor - 3.0;
        self.rect(left, y, right - left, 3.0, edge, 1.0)?;
        self.rect(left + 1.0, y + 1.0, right - left - 2.0, 1.0, base, 1.0)?;
        let mut x = left + 3.0;
        while x < right - 3.0 {
            self.rect(x, y + 1.0, 1.0, 1.0, light, 1.0)?;
            x += 4.0;
        }
        for fx in [left - 1.0, right] {
            self.rect(fx, y, 1.0, 1.0, light, 1.0)?;
            self.rect(fx, y + 2.0, 1.0, 1.0, light, 1.0)?;
        }
        Ok(())
    }

    /// Màng loa trầm phập phồng theo độ to: nắp giữa to ra, vòng sáng quanh màng.
    fn cones(&self, cones: &[(f32, f32, f32)], x: f32, y: f32) -> Result<()> {
        let level = if self.v.playing { self.v.level } else { 0.0 };
        if level <= 0.02 {
            return Ok(());
        }
        let beat = self.v.rhythm.pulse;
        for &(cx, cy, r) in cones.iter().filter(|c| c.2 >= 5.0) {
            let (cx, cy) = (x + cx - 0.5, y + cy - 0.5);
            self.ring(cx, cy, r - 2.0, 0x5d5675, level * (0.5 + 0.5 * beat))?;
            self.disc(cx, cy, (r * 0.35 + level * beat * 1.6).round(), 0x1b1822, 1.0)?;
        }
        Ok(())
    }

    /// Hình tròn đặc theo ô nguyên, tâm `(cx, cy)` (toạ độ chưa lật).
    fn disc(&self, cx: f32, cy: f32, r: f32, hex: u32, alpha: f32) -> Result<()> {
        let r = r.max(1.0);
        for dy in -(r as i32)..=(r as i32) {
            let half = ((r * r - (dy * dy) as f32).max(0.0)).sqrt().round();
            self.rect(
                (cx - half).round(),
                (cy + dy as f32).round(),
                half * 2.0 + 1.0,
                1.0,
                hex,
                alpha,
            )?;
        }
        Ok(())
    }

    /// Vòng tròn 1 ô (các ô biên của `disc`).
    fn ring(&self, cx: f32, cy: f32, r: f32, hex: u32, alpha: f32) -> Result<()> {
        let r = r.max(1.0);
        for dy in -(r as i32)..=(r as i32) {
            let half = ((r * r - (dy * dy) as f32).max(0.0)).sqrt().round();
            let row = (cy + dy as f32).round();
            if dy.unsigned_abs() as f32 >= r - 0.5 {
                self.rect((cx - half).round(), row, half * 2.0 + 1.0, 1.0, hex, alpha)?;
            } else {
                self.rect((cx - half).round(), row, 1.0, 1.0, hex, alpha)?;
                self.rect((cx + half).round(), row, 1.0, 1.0, hex, alpha)?;
            }
        }
        Ok(())
    }

    /// Vệt sáng quay trên đĩa than (đang phát thì quay, 33 vòng/phút).
    fn record(&self, x: f32, y: f32) -> Result<()> {
        let ((cx, cy), (rx, ry)) = art::RECORD;
        let angle = if self.v.playing { self.t * 3.46 } else { 0.8 };
        for (offset, alpha) in [(0.0, 0.9), (0.35, 0.45)] {
            let a = angle - offset;
            let gx = (x + cx + a.cos() * rx * 0.8 - 0.5).round();
            let gy = (y + cy + a.sin() * ry * 0.8 - 0.5).round();
            self.rect(gx, gy, 2.0, 1.0, 0x9a93ac, alpha)?;
        }
        Ok(())
    }

    fn intensity(&self) -> f32 {
        match self.v.effects.intensity {
            MusicIntensity::Low => 0.45,
            MusicIntensity::Medium => 0.72,
            MusicIntensity::High => 1.0,
        }
    }

    /// Màn LED 27×8 nằm giữa bậu cửa sổ và máy phát, vừa cả chiếc radio cao nhất.
    fn bars(&self, center: f32, top: f32) -> Result<()> {
        let left = center - 13.0;
        self.rect(left, top, 27.0, 8.0, LINE, 1.0)?;
        self.rect(left + 1.0, top + 1.0, 25.0, 6.0, 0x182132, 1.0)?;
        for (i, &level) in self.v.rhythm.bars.iter().enumerate() {
            let x = left + 24.0 - i as f32 * 2.0;
            let height = (level.sqrt() * (4.0 + 2.0 * self.intensity())).ceil();
            self.rect(x, top + 7.0 - height, 1.0, height, 0x58edc9, 1.0)?;
            if height > 0.0 {
                let color = if height >= 5.0 { 0xff7298 } else { 0xffdc77 };
                self.rect(x, top + 7.0 - height, 1.0, 1.0, color, 1.0)?;
            }
        }
        Ok(())
    }

    /// Cung sóng mở rộng từ đỉnh loa mỗi khi mức âm thanh bật lên.
    fn waves(&self, x: f32, y: f32) -> Result<()> {
        let phase = self.v.rhythm.wave;
        if phase >= 1.0 {
            return Ok(());
        }
        for delay in [0.0, 0.24] {
            let age = phase - delay;
            if age < 0.0 {
                continue;
            }
            let radius = 5.0 + age * (12.0 + self.intensity() * 11.0);
            let alpha = (1.0 - phase) * (0.5 + self.intensity() * 0.5);
            for dx in -(radius as i32)..=radius as i32 {
                let dy = (radius * radius - (dx * dx) as f32).sqrt().round();
                self.rect(x + dx as f32, y - 2.0 - dy, 1.0, 2.0, 0x55accc, alpha)?;
                self.rect(x + dx as f32, y - 3.0 - dy, 1.0, 1.0, 0xe1ffff, alpha)?;
            }
        }
        Ok(())
    }

    /// Nốt bay lên từ máy phát, nhạc càng to càng rõ. Hình nốt không lật.
    fn notes(&self, x: f32, y: f32) -> Result<()> {
        let intensity = self.intensity();
        let strength = (0.5 + intensity * (self.v.level + self.v.rhythm.pulse * 0.6)).min(1.0);
        for i in 0..NOTES {
            let a = (self.v.rhythm.flight_time / NOTE_CYCLE + i as f64 / NOTES as f64).fract() as f32;
            let alpha = strength * (1.0 - a).powf(0.7) * (a * 6.0).min(1.0);
            let glyph = if i % 2 == 0 { NOTE_SINGLE } else { NOTE_DOUBLE };
            let sway = (a * TAU + i as f32).sin() * 3.0;
            let inset = if self.v.effects.bars { 18.0 } else { 6.0 };
            let nx = x - inset + (i as f32 % 3.0 - 1.0) * 4.0 + sway - a * 18.0;
            let ny = y - a * NOTE_RISE;
            let gw = glyph[0].len() as f32;
            let gx = if self.mirror {
                self.width - nx - gw / 2.0
            } else {
                nx - gw / 2.0
            }
            .round();
            let gy = (ny - glyph.len() as f32).round();
            let color = NOTE_COLORS[i % NOTE_COLORS.len()];
            self.glyph(glyph, gx + 1.0, gy + 1.0, LINE, alpha * 0.85)?;
            self.glyph(glyph, gx, gy, color, alpha)?;
        }
        Ok(())
    }

    /// Tim hồng bay lên cạnh pet, lệch pha để không che nhau.
    fn hearts(&self) -> Result<()> {
        for i in 0..3 {
            let a = (self.v.rhythm.flight_time / 3.8 + i as f64 / 3.0).fract() as f32;
            let x = self.pet_x - self.pet_half - 5.0 + (a * TAU + i as f32 * 2.0).sin() * 6.0 + a * 16.0;
            let x = if self.mirror { self.width - x } else { x }.round() - 3.0;
            let y = (self.floor - 33.0 - a * 68.0).round();
            let alpha = (a * std::f32::consts::PI).sin() * (0.62 + self.intensity() * 0.38);
            self.glyph(HEART, x, y + 1.0, 0x6e3257, alpha)?;
            self.glyph(HEART, x, y, [0xff5795, 0xff858b, 0xed74c5][i], alpha)?;
            self.rect_abs(x + 1.0, y + 1.0, 2.0, 1.0, 0xffefec, alpha)?;
        }
        Ok(())
    }

    /// Hai sao băng lướt chéo sát mái, đuôi vàng dài hơn ở cường độ cao.
    fn shooting_stars(&self) -> Result<()> {
        for i in 0..2 {
            let a = (self.v.rhythm.flight_time / 3.0 + i as f64 * 0.5).fract() as f32;
            let x = (12.0 + a * (self.width - 24.0)).round();
            let y = (6.0 + 25.0 * a + 5.0 * i as f32).round();
            let alpha = (a * std::f32::consts::PI).sin();
            let length = (6.0 + self.intensity() * 12.0) as usize;
            for n in 1..=length {
                let fade = 1.0 - n as f32 / length as f32;
                self.rect(
                    x - n as f32,
                    y - (n as f32 * 0.17).round(),
                    1.0,
                    1.0,
                    0xffad58,
                    alpha * fade,
                )?;
            }
            let gx = if self.mirror { self.width - x - 1.0 } else { x };
            self.glyph(STAR, gx - 2.0, y - 2.0, 0xffc747, alpha)?;
            self.rect_abs(gx, y - 1.0, 1.0, 3.0, 0xfffce8, alpha)?;
        }
        Ok(())
    }

    /// Hình một màu (`#` là ô tô) ở toạ độ thật, không lật.
    fn glyph(&self, rows: &[&str], x: f32, y: f32, hex: u32, alpha: f32) -> Result<()> {
        for (row, line) in rows.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if ch == '#' {
                    self.rect_abs(x + col as f32, y + row as f32, 1.0, 1.0, hex, alpha)?;
                }
            }
        }
        Ok(())
    }

    /// Hiệu ứng nền của góc, toạ độ thật (các hạt đối xứng nên không cần lật).
    fn effect(&self) -> Result<()> {
        let (w, h, t) = (self.width, self.floor, self.v.rhythm.flight_time as f32);
        for i in 0..PARTICLES {
            let unit = |salt: u64| (hash(i as u64, salt + self.v.effect as u64 * 97) % 10_000) as f32 / 10_000.0;
            let (bx, phase, speed) = (4.0 + unit(1) * (w - 8.0), unit(2), 0.7 + unit(3) * 0.6);
            match self.v.effect {
                Effect::Fireflies => {
                    let by = 24.0 + unit(4) * (h - 44.0);
                    let x = (bx + (t * 0.6 * speed + phase * 6.0).sin() * 8.0).round();
                    let y = (by + (t * 0.8 * speed + phase * 5.0).cos() * 5.0).round();
                    let blink = 0.5 + 0.5 * (t * 2.6 * speed + phase * 9.0).sin();
                    let brush = self.canvas.brush(Color::hex(0xe8f59a, 0.18 * blink))?.into();
                    self.canvas.fill_circle(x + 1.0, y + 1.0, 3.5, &brush);
                    self.rect_abs(x, y, 2.0, 2.0, 0xd6ec7e, blink)?;
                    self.rect_abs(x, y, 1.0, 1.0, 0xfdffe0, blink)?;
                }
                Effect::Petals | Effect::Leaves => {
                    let a = (t / (9.0 / speed) + phase).fract();
                    let x = (bx + (a * 7.0 + phase * 6.0).sin() * 6.0 + a * 12.0).round();
                    let y = (a * (h + 6.0) - 6.0).round();
                    let alpha = ((h - y) / 8.0).clamp(0.0, 1.0);
                    let turn = (t * 3.0 * speed + phase * 9.0).sin() > 0.0;
                    let (w1, h1) = if turn { (2.0, 1.0) } else { (1.0, 2.0) };
                    if self.v.effect == Effect::Petals {
                        self.rect_abs(x, y, w1, h1, 0xf2b8c6, alpha)?;
                        self.rect_abs(x + w1, y, 1.0, 1.0, 0xd8879e, alpha)?;
                    } else {
                        let color = [0xd99a4e, 0xc0703a, 0xe6c05a][i % 3];
                        self.rect_abs(x, y, w1 + 1.0, h1 + 1.0, color, alpha)?;
                        self.rect_abs(x, y, 1.0, 1.0, 0x8e4e30, alpha)?;
                    }
                }
                Effect::Snow => {
                    let a = (t / (12.0 / speed) + phase).fract();
                    let x = (bx + (a * 5.0 + phase * 7.0).sin() * 4.0).round();
                    let y = (a * (h + 4.0) - 4.0).round();
                    let size = if i % 2 == 0 { 2.0 } else { 1.0 };
                    self.rect_abs(x, y, size, size, 0xf4f6ff, 0.9 * ((h - y) / 6.0).clamp(0.0, 1.0))?;
                }
                Effect::Bubbles => {
                    let a = (t / (8.0 / speed) + phase).fract();
                    let x = (bx + (a * 8.0 + phase * 6.0).sin() * 3.0).round();
                    let y = (h - 4.0 - a * (h - 8.0)).round();
                    let alpha = 0.85 * (1.0 - a * 0.6) * (a * 8.0).min(1.0);
                    self.rect_abs(x + 1.0, y, 2.0, 1.0, 0xbfe6f2, alpha)?;
                    self.rect_abs(x + 1.0, y + 3.0, 2.0, 1.0, 0xbfe6f2, alpha)?;
                    self.rect_abs(x, y + 1.0, 1.0, 2.0, 0xbfe6f2, alpha)?;
                    self.rect_abs(x + 3.0, y + 1.0, 1.0, 2.0, 0xbfe6f2, alpha)?;
                    self.rect_abs(x + 1.0, y + 1.0, 1.0, 1.0, 0xffffff, alpha)?;
                }
                Effect::Sparkles => {
                    let y = (12.0 + unit(4) * (h - 30.0)).round();
                    let s = (t * 2.0 * speed + phase * 9.0).sin();
                    if s > 0.2 {
                        let arm = if s > 0.75 { 2.0 } else { 1.0 };
                        let x = bx.round();
                        self.rect_abs(x - arm, y, arm * 2.0 + 1.0, 1.0, 0xfff2b0, s)?;
                        self.rect_abs(x, y - arm, 1.0, arm * 2.0 + 1.0, 0xfff2b0, s)?;
                        self.rect_abs(x, y, 1.0, 1.0, 0xffffff, s)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn player_art(player: Player) -> &'static Art {
    match player {
        Player::Boombox => &art::BOOMBOX,
        Player::Turntable => &art::TURNTABLE,
        Player::Radio => &art::RADIO,
    }
}

fn speaker_art(speaker: Speaker) -> (&'static Art, &'static [(f32, f32, f32)]) {
    match speaker {
        Speaker::Tower => (&art::TOWER, art::TOWER_CONES),
        Speaker::Stack => (&art::STACK, art::STACK_CONES),
        Speaker::Pa => (&art::PA, art::PA_CONES),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hinh_do_vat_du_mau_va_hang_bang_nhau() {
        let all = [
            &art::BOOMBOX,
            &art::TURNTABLE,
            &art::RADIO,
            &art::TOWER,
            &art::STACK,
            &art::PA,
        ];
        for a in all {
            let width = a.width() as usize;
            for row in a.rows {
                assert_eq!(row.chars().count(), width, "hàng lệch: {row}");
                for ch in row.chars().filter(|c| *c != ' ') {
                    assert!(a.color(ch).is_some(), "thiếu màu '{ch}'");
                }
            }
        }
    }

    #[test]
    fn may_va_loa_vua_goc() {
        use crate::sim::music::{PLAYER_ROOM, WIDTH};
        for player in [Player::Boombox, Player::Turntable, Player::Radio] {
            assert!(player_art(player).width() + EDGE_GAP * 2.0 <= PLAYER_ROOM as f32);
        }
        // Pet 60 px ngồi ở chỗ của nó: loa to nhất vẫn nằm trọn trong góc.
        let pet_left = WIDTH as f32 - PLAYER_ROOM as f32 - 60.0;
        for speaker in [Speaker::Tower, Speaker::Stack, Speaker::Pa] {
            assert!(pet_left - SPEAKER_GAP - speaker_art(speaker).0.width() >= 0.0);
        }
    }
}
