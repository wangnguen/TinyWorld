//! Draws the clock of a focus session (`sim::focus`): a desk clock on the ground that counts down, with the decorations
//! the user has earned on top of it and beside it. The lamp shines while the user works. One layer below the pets.
//! Everything is drawn for the right end of the ground and mirrored for the left one, except the digits. The pictures in
//! `art.rs` come from scripts/study-art.mjs.

mod art;

use crate::corner_button;
use crate::gfx::{Canvas, Gfx, Layer, scale};
use crate::room::{Easel, WOOD};
use crate::sim::Point;
use crate::sim::focus::{CLOCK_ROOM, Piece};
use crate::sim::music::Area;
use anyhow::Result;
use art::Art;

/// Height of the layer above the ground (px at a pet size of 100%): the clock, what stands on it, light and steam.
const ABOVE: f64 = 62.0;
/// The clock with its feet, and how far it stands from the edge of the screen.
const CLOCK: (f32, f32) = (60.0, 27.0);
const EDGE_GAP: f32 = 4.0;
/// Between the clock, the piece beside it and the pet.
const GAP: f32 = 2.0;
/// Middle of each piece on the clock, from its inner end: by the pet, in the middle, by the edge.
const PLACES: [f32; 3] = [10.5, 30.0, 49.5];
/// The tallest and widest piece on the clock.
const ON_TOP: (f32, f32) = (19.0, 22.0);
const LINE: u32 = 0x2b2633;
const SCREEN: u32 = 0x1d2136;
/// Digits while the user works and while they rest.
const AMBER: u32 = 0xffc35c;
const GREEN: u32 = 0x8fe0a0;

/// The decoration in each place, in the order of `Slot::ALL`.
pub type Placed = [Option<Piece>; 4];

/// What to draw this time.
pub struct View {
    pub area: Area,
    /// 0 to 1.
    pub fade: f64,
    /// The user works: the lamp shines and the digits are amber. During a rest it is off and they are green.
    pub working: bool,
    /// Seconds left on the clock.
    pub left: f64,
    pub placed: Placed,
    /// Seconds, for what moves.
    pub now: f64,
}

/// Room between the edge of the screen and the pet (px for pets of 100%): the clock, and `placed` on the ground beside it.
pub fn room(placed: &Placed) -> f64 {
    CLOCK_ROOM + placed[3].map_or(0.0, |piece| f64::from(picture(piece).width() + GAP))
}

/// Where the buttons of the clock go, above what stands on it: the cross that ends the session, by the edge of the
/// screen, and the one that ends a rest.
pub fn button_spots(area: &Area) -> (Point, Point) {
    let r = corner_button::SMALL_R;
    let side = f64::from(area.side);
    let edge = if area.side > 0 { area.right } else { area.left };
    let x = edge - side * (f64::from(EDGE_GAP) + r);
    let y = top(area) - corner_button::GAP - r;
    let stop = Point { x, y };
    let skip = Point {
        x: x - side * (2.0 * r + corner_button::GAP),
        y,
    };
    (stop, skip)
}

/// Height at which the pieces on the clock end.
fn top(area: &Area) -> f64 {
    area.floor - f64::from(CLOCK.1 + ON_TOP.1) * area.scale
}

/// `point` is on the clock, on what stands around it or between it and its buttons.
pub fn over(area: &Area, point: Point) -> bool {
    let above = 2.0 * (corner_button::SMALL_R + corner_button::GAP);
    point.x >= area.left && point.x <= area.right && point.y >= top(area) - above && point.y <= area.floor
}

pub struct StudyCorner {
    layer: Layer,
    shown: bool,
}

impl StudyCorner {
    pub fn new(mut layer: Layer) -> Result<Self> {
        layer.set_visible(false)?;
        Ok(Self { layer, shown: false })
    }

    /// Draws `view`, or hides the corner. `px`: screen pixels per CSS pixel of the overlay.
    pub fn update(&mut self, gfx: &Gfx, view: Option<&View>, px: f64) -> Result<()> {
        let Some(v) = view.filter(|v| v.fade > 0.0) else {
            if self.shown {
                self.shown = false;
                self.layer.set_visible(false)?;
            }
            return Ok(());
        };
        let k = v.area.scale;
        let (left, top) = (v.area.left, v.area.floor - ABOVE * k);
        self.layer.resize(
            gfx,
            (((v.area.right - v.area.left) * px).ceil() as u32).max(1),
            ((ABOVE * k * px).ceil() as u32).max(1),
        )?;
        self.layer
            .move_to((left * px).round() as f32, (top * px).round() as f32)?;
        self.layer.set_opacity(v.fade as f32)?;
        if !self.shown {
            self.shown = true;
            self.layer.set_visible(true)?;
        }
        self.layer.draw(|canvas| paint(canvas, v, px))
    }
}

/// Draws the clock and everything around it from the top left of `canvas`.
fn paint(canvas: &Canvas, v: &View, px: f64) -> Result<()> {
    let k = v.area.scale;
    let pixel_scale = (px * k) as f32;
    canvas.transform(&scale(pixel_scale, pixel_scale));
    canvas.pixel_art(true);
    let done = Scene {
        easel: Easel {
            canvas,
            width: ((v.area.right - v.area.left) / k) as f32,
            mirror: v.area.side < 0,
            pixel_scale,
        },
        v,
        floor: ABOVE as f32,
    }
    .paint();
    canvas.pixel_art(false);
    done
}

struct Scene<'a> {
    easel: Easel<'a>,
    v: &'a View,
    floor: f32,
}

impl Scene<'_> {
    fn paint(&self) -> Result<()> {
        let e = &self.easel;
        let [lamp, desk, toy, floor] = self.v.placed;
        let x = e.width - EDGE_GAP - CLOCK.0;
        let y = self.floor - CLOCK.1;
        if let Some(piece) = floor {
            let art = picture(piece);
            self.draw(art, piece.color, x - GAP - art.width(), self.floor - art.height())?;
        }
        let at = |place: usize, art: &Art| (x + PLACES[place] - art.width() / 2.0).round();
        if let Some(piece) = lamp
            && self.v.working
        {
            let art = picture(piece);
            self.glow(at(2, art) + art.width() / 2.0, y - art.height() + 8.0)?;
        }
        self.clock(x, y)?;
        for (place, piece) in [toy, desk, lamp].into_iter().enumerate() {
            let Some(piece) = piece else { continue };
            let art = picture(piece);
            let (left, top) = (at(place, art), y - art.height());
            self.draw(art, piece.color, left, top)?;
            if piece.name() == "mug" {
                self.steam(left + 5.0, top)?;
            }
        }
        Ok(())
    }

    fn draw(&self, art: &Art, color: usize, x: f32, y: f32) -> Result<()> {
        let palette = art.palettes[color.min(art.palettes.len() - 1)];
        let find = |ch| palette.iter().find(|(letter, _)| *letter == ch).map(|(_, hex)| *hex);
        self.easel.art(art.rows, find, x, y)
    }

    /// Soft light around a lamp.
    fn glow(&self, x: f32, y: f32) -> Result<()> {
        for (r, alpha) in [(17.0f32, 0.10), (12.0, 0.14), (7.0, 0.2)] {
            for dy in -(r as i32)..=(r as i32) {
                let half = (r * r - (dy * dy) as f32).sqrt().round();
                self.easel
                    .rect(x - half, y + dy as f32, 2.0 * half + 1.0, 1.0, 0xffe9a8, alpha)?;
            }
        }
        Ok(())
    }

    /// Two wisps over a hot mug.
    fn steam(&self, x: f32, y: f32) -> Result<()> {
        for (i, dx) in [0.0f32, 4.0].into_iter().enumerate() {
            let t = (self.v.now * 0.35 + i as f64 * 0.5).fract() as f32;
            let sway = (t * 9.0 + i as f32).sin().round();
            let alpha = 0.55 * (t * std::f32::consts::PI).sin();
            self.easel
                .rect(x + dx + sway, y - 1.0 - (t * 7.0).round(), 1.0, 2.0, 0xffffff, alpha)?;
        }
        Ok(())
    }

    /// The clock: a wooden case on two feet with the minutes and seconds left. Only the case is mirrored.
    fn clock(&self, x: f32, y: f32) -> Result<()> {
        let e = &self.easel;
        let (w, h) = (CLOCK.0, CLOCK.1 - 2.0);
        let (light, _, dark) = WOOD;
        for foot in [6.0, w - 12.0] {
            e.rect(x + foot, y + h, 6.0, 2.0, LINE, 1.0)?;
        }
        // The corners of the case are cut.
        e.rect(x + 1.0, y, w - 2.0, h, LINE, 1.0)?;
        e.rect(x, y + 1.0, w, h - 2.0, LINE, 1.0)?;
        e.rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, light, 1.0)?;
        e.rect(x + 1.0, y + h - 3.0, w - 2.0, 2.0, dark, 1.0)?;
        e.rect(x + 3.0, y + 3.0, w - 6.0, h - 7.0, LINE, 1.0)?;
        e.rect(x + 4.0, y + 4.0, w - 8.0, h - 9.0, SCREEN, 1.0)?;

        let x = if e.mirror { e.width - x - w } else { x };
        let color = if self.v.working { AMBER } else { GREEN };
        let left = self.v.left.max(0.0).ceil() as u32;
        let (minutes, seconds) = ((left / 60).min(99), left % 60);
        for (dx, digit) in [
            (8.0, minutes / 10),
            (18.0, minutes % 10),
            (34.0, seconds / 10),
            (44.0, seconds % 10),
        ] {
            self.digit(x + dx, y + 5.0, digit as usize, color)?;
        }
        // The colon blinks once a second.
        let bright = if self.v.left.rem_euclid(1.0) >= 0.5 { 1.0 } else { 0.35 };
        for dy in [9.0, 14.0] {
            e.rect_abs(x + 29.0, y + dy, 2.0, 2.0, color, bright)?;
        }
        Ok(())
    }

    /// A digit of 8×13 with strokes two wide.
    fn digit(&self, x: f32, y: f32, digit: usize, color: u32) -> Result<()> {
        // Segments: top, upper left, upper right, middle, lower left, lower right, bottom.
        const ON: [u8; 10] = [
            0b1110111, 0b0100100, 0b1011101, 0b1101101, 0b0101110, 0b1101011, 0b1111011, 0b0100101, 0b1111111,
            0b1101111,
        ];
        const SEGMENTS: [(f32, f32, f32, f32); 7] = [
            (0.0, 0.0, 8.0, 2.0),
            (0.0, 0.0, 2.0, 7.0),
            (6.0, 0.0, 2.0, 7.0),
            (0.0, 5.0, 8.0, 2.0),
            (0.0, 6.0, 2.0, 7.0),
            (6.0, 6.0, 2.0, 7.0),
            (0.0, 11.0, 8.0, 2.0),
        ];
        for (i, (sx, sy, w, h)) in SEGMENTS.into_iter().enumerate() {
            if ON[digit % 10] >> i & 1 == 1 {
                self.easel.rect_abs(x + sx, y + sy, w, h, color, 1.0)?;
            }
        }
        Ok(())
    }
}

fn picture(piece: Piece) -> &'static Art {
    match piece.name() {
        "mushroom" => &art::MUSHROOM,
        "lantern" => &art::LANTERN,
        "moon" => &art::MOON,
        "reading" => &art::READING,
        "candle" => &art::CANDLE,
        "lava" => &art::LAVA,
        "jar" => &art::JAR,
        "mug" => &art::MUG,
        "boba" => &art::BOBA,
        "cactus" => &art::CACTUS,
        "fishbowl" => &art::FISHBOWL,
        "books" => &art::BOOKS,
        "hourglass" => &art::HOURGLASS,
        "pencils" => &art::PENCILS,
        "duck" => &art::DUCK,
        "kitten" => &art::KITTEN,
        "teddy" => &art::TEDDY,
        "snowglobe" => &art::SNOWGLOBE,
        "radio" => &art::RADIO,
        "headphones" => &art::HEADPHONES,
        "robot" => &art::ROBOT,
        "plant" => &art::PLANT,
        "globe" => &art::GLOBE,
        "beanbag" => &art::BEANBAG,
        "easel" => &art::EASEL,
        "telescope" => &art::TELESCOPE,
        "guitar" => &art::GUITAR,
        _ => &art::GIFTS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Offscreen;
    use crate::sim::focus::{COLORS, DECORATIONS, Slot, layout};

    #[test]
    fn every_picture_is_complete() {
        let mut seen: Vec<*const Art> = Vec::new();
        for item in 0..DECORATIONS.len() {
            let art = picture(Piece { item, color: 0 });
            assert!(!seen.contains(&(art as *const Art)), "two pieces share a picture");
            seen.push(art);
            assert_eq!(art.palettes.len(), COLORS);
            for row in art.rows {
                assert_eq!(row.chars().count(), art.width() as usize, "uneven row: {row}");
                for ch in row.chars().filter(|c| *c != ' ') {
                    for palette in art.palettes {
                        assert!(palette.iter().any(|(letter, _)| *letter == ch), "no color for '{ch}'");
                    }
                }
            }
            // Nothing floats: the last row is part of the picture.
            assert!(art.rows.last().is_some_and(|row| !row.trim().is_empty()));
        }
    }

    #[test]
    fn pieces_fit_their_places() {
        for piece in Piece::all() {
            let art = picture(piece);
            let (width, height) = match piece.slot() {
                Slot::Floor => (46.0, 48.0),
                Slot::Lamp | Slot::Desk | Slot::Toy => ON_TOP,
            };
            assert!(
                art.width() <= width && art.height() <= height,
                "{} is too big",
                piece.key()
            );
        }
        // Neighbours on the clock do not touch, the outer ones stay on it.
        let half = ON_TOP.0 / 2.0;
        assert!(PLACES.windows(2).all(|pair| pair[1] - pair[0] >= ON_TOP.0));
        assert!(PLACES[0] >= half && PLACES[2] + half <= CLOCK.0);
        assert!(f64::from(CLOCK.1 + ON_TOP.1) < ABOVE);
    }

    #[test]
    fn the_room_leaves_a_gap_before_the_pet() {
        assert_eq!(room(&[None; 4]), CLOCK_ROOM);
        let plant = Piece::from_key("plant-0");
        let width = f64::from(picture(plant.unwrap()).width());
        assert_eq!(room(&[None, None, None, plant]), CLOCK_ROOM + width + 2.0);
        assert!(CLOCK_ROOM > f64::from(EDGE_GAP + CLOCK.0));
    }

    #[test]
    fn buttons_lie_above_the_clock_on_both_sides() {
        for (side, edge) in [(1, 1000.0), (-1, 0.0)] {
            for k in [0.5, 1.0, 2.0] {
                let area = layout(side, edge, 600.0, CLOCK_ROOM * k, 60.0 * k, k);
                let (stop, skip) = button_spots(&area);
                assert!(over(&area, stop), "side {side} size {k}");
                assert!((stop.x - skip.x).abs() > 2.0 * corner_button::SMALL_R);
                assert!(stop.y < 600.0 - f64::from(CLOCK.1 + ON_TOP.1) * k);
                assert!(!over(&area, Point { x: area.spot, y: 590.0 }));
            }
        }
    }

    /// Draws the corner into PNG files to look at: set TINYWORLD_PREVIEW to a folder and run with `--ignored`.
    #[test]
    #[ignore = "writes pictures"]
    fn writes_pictures() {
        let folder = std::path::PathBuf::from(std::env::var("TINYWORLD_PREVIEW").unwrap());
        let set = |keys: [&str; 4]| keys.map(Piece::from_key);
        let sets = [
            ("plain", 1, 1.0, true, [None; 4]),
            ("one", 1, 1.0, true, set(["mushroom-0", "mug-0", "duck-0", "plant-0"])),
            (
                "two",
                -1,
                1.0,
                false,
                set(["lantern-1", "cactus-1", "teddy-0", "globe-0"]),
            ),
            (
                "three",
                1,
                1.0,
                true,
                set(["jar-0", "boba-0", "kitten-0", "telescope-0"]),
            ),
            (
                "four",
                -1,
                1.0,
                true,
                set(["reading-1", "books-1", "robot-1", "guitar-0"]),
            ),
            (
                "large",
                1,
                1.5,
                true,
                set(["candle-0", "hourglass-1", "radio-1", "easel-1"]),
            ),
            (
                "small",
                1,
                0.5,
                true,
                set(["moon-1", "pencils-1", "snowglobe-0", "gifts-0"]),
            ),
        ];
        for (name, side, k, working, placed) in sets {
            let room = room(&placed) * k;
            let v = View {
                area: layout(side, if side < 0 { 0.0 } else { room }, ABOVE * k, room, 60.0 * k, k),
                fade: 1.0,
                working,
                left: 1478.4,
                placed,
                now: 0.2,
            };
            let (w, h) = (room.ceil() as u32, (ABOVE * k).ceil() as u32);
            let pixels = Offscreen::new(w, h)
                .unwrap()
                .paint(|canvas| paint(canvas, &v, 1.0))
                .unwrap();
            let file = folder.join(format!("study-corner-{name}.png"));
            image::save_buffer(file, &pixels, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
}
