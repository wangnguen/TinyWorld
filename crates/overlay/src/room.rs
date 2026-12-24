//! Drawing at an end of the ground, for the music corner and the clock of a focus session: pixels of one size on a common
//! grid (`Easel`), and the walls and floor of the music corner. Everything is drawn for the right edge of the screen and
//! mirrored for the left one.

use crate::gfx::{Canvas, Color};
use anyhow::Result;

/// Height of the wall above the ground, and of the wooden floor (px at a pet size of 100%).
pub const WALL: f32 = 64.0;
pub const FLOOR_BAND: f32 = 5.0;
/// Height of the wood panelling at the foot of the wall.
const PANEL: f32 = 14.0;
/// Furniture stays inside the wooden posts.
pub const FRAME_IN: f32 = 5.0;
/// Wood of the frame: light, middle, dark.
pub const WOOD: (u32, u32, u32) = (0xbfa488, 0x9c8066, 0x846a54);

/// Draws on the grid of a room, whatever the size of the pets.
#[derive(Clone, Copy)]
pub struct Easel<'a> {
    pub canvas: &'a Canvas,
    /// Width of the room (px of the scene).
    pub width: f32,
    /// The room is at the left edge: everything is mirrored.
    pub mirror: bool,
    /// Screen pixels per px of the scene (pet size × DPI).
    pub pixel_scale: f32,
}

impl Easel<'_> {
    /// A rectangle in the coordinates of a room at the right edge.
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, hex: u32, alpha: f32) -> Result<()> {
        let x = if self.mirror { self.width - x - w } else { x };
        self.rect_abs(x, y, w, h, hex, alpha)
    }

    /// Ô chữ nhật ở toạ độ thật của cảnh (không lật). Mép ô làm tròn theo điểm ảnh thật, ô mảnh hơn một điểm ảnh thật thì
    /// giữ một điểm ảnh: pet 50% thì nét 1 px không lúc có lúc mất, pet 75%, 150% thì các nét 1 px dày đều nhau.
    pub fn rect_abs(&self, x: f32, y: f32, w: f32, h: f32, hex: u32, alpha: f32) -> Result<()> {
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

    /// A picture made of `rows` of letters with its top left corner at `(x, y)`: every run of one color in a row is one
    /// rectangle. Letters without a color stay empty.
    pub fn art(&self, rows: &[&str], color: impl Fn(char) -> Option<u32>, x: f32, y: f32) -> Result<()> {
        for (row, line) in rows.iter().enumerate() {
            let cells: Vec<char> = line.chars().collect();
            let mut i = 0;
            while i < cells.len() {
                let ch = cells[i];
                let start = i;
                while i < cells.len() && cells[i] == ch {
                    i += 1;
                }
                if let Some(color) = color(ch) {
                    self.rect(x + start as f32, y + row as f32, (i - start) as f32, 1.0, color, 1.0)?;
                }
            }
        }
        Ok(())
    }

    /// The empty room standing on the ground at `floor`: wallpaper (`paper` with faint stripes of the second color), wood
    /// panelling, wooden floor, beam and posts. The wall is opaque, or the windows behind it make the room look blurred.
    pub fn room(&self, floor: f32, paper: (u32, u32)) -> Result<()> {
        let (w, f) = (self.width, floor);
        let top = f - WALL;
        let (light, mid, dark) = WOOD;
        let (paper, stripe) = paper;
        // Tường giấy dán, sọc nhạt. Pet dưới 100% thì bỏ sọc: sọc 1 px giữ một điểm ảnh thật nên dày gấp đôi, rối mắt.
        let (inner, inner_w) = (4.0, w - 8.0);
        self.rect(inner, top, inner_w, WALL - FLOOR_BAND, paper, 1.0)?;
        let mut x = inner + 4.0;
        while self.pixel_scale >= 1.0 && x < inner + inner_w {
            self.rect(x, top, 1.0, WALL - FLOOR_BAND - PANEL, stripe, 1.0)?;
            x += 8.0;
        }
        // Ốp gỗ chân tường.
        let wainscot = f - FLOOR_BAND - PANEL;
        self.rect(inner, wainscot, inner_w, PANEL, 0xc2a88e, 0.9)?;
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
        Ok(())
    }

    /// A window of 22×16 with its top left corner at `(x, y)`: moon and twinkling stars at night, clouds by day. `t` is
    /// the time in seconds.
    pub fn window(&self, x: f32, y: f32, night: bool, t: f32) -> Result<()> {
        let (light, mid, dark) = WOOD;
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
                let twinkle = 0.5 + 0.3 * (t * 1.2 + sx).sin();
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
}
