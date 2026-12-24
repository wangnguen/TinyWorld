//! The round buttons of the music corner and of the clock of a focus session. Both let the mouse through, so these are the
//! only parts that take it. On the room of the music corner the note opens and closes the music panel (`music_panel.rs`)
//! and the smaller cross leaves the corner while the music goes on. Above the clock a cross ends the session and another
//! button ends a rest early (`study_corner::button_spots`). All but the note show only while the cursor is there. Fixed
//! size, drawn like the buttons beside a pet (`actions.rs`).

use crate::gfx::{Color, Gfx, Group, Layer, point, scale};
use crate::sim::music::Area;
use crate::sim::{Point, js_round};
use anyhow::Result;
use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;

/// Radius (CSS pixels).
const R: f64 = 11.0;
/// Distance from the inner end of the room, and how far the button reaches above the roof.
const INSET: f64 = 5.0;
const RISE: f64 = 3.0;
/// Radius of the smaller buttons, and between two of them.
pub const SMALL_R: f64 = 8.0;
pub const GAP: f64 = 4.0;
const BORDER: f32 = 2.0;
const SHADOW: f32 = 2.0;
const INK: Color = Color::hex(0x2a2340, 1.0);
const PAPER: Color = Color::hex(0xfffaf0, 1.0);
const HOT: Color = Color::hex(0xffe08a, 1.0);
/// The panel is open.
const ON: Color = Color::hex(0xd9c8ff, 1.0);
const FADE_SECONDS: f32 = 0.3;
const NOTE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M6.2 11.8V3.4l7-1.6v8.4M6.2 5.8l7-1.6" fill="none" stroke="#2a2340" stroke-width="1.7" stroke-linejoin="round"/><ellipse cx="4.3" cy="12" rx="2.3" ry="1.9" fill="#2a2340"/><ellipse cx="11.3" cy="10.4" rx="2.3" ry="1.9" fill="#2a2340"/></svg>"##;

const CROSS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8" stroke="#2a2340" stroke-width="2.4" stroke-linecap="round"/></svg>"##;

/// A triangle against a bar: on to the next round.
const SKIP: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3 3.5 10 8l-7 4.5z" fill="#2a2340" stroke="#2a2340" stroke-width="1.6" stroke-linejoin="round"/><path d="M12.6 3.4v9.2" stroke="#2a2340" stroke-width="2.4" stroke-linecap="round"/></svg>"##;

/// Center of the note in the corner at `area` whose roof is at `roof`: at the inner top, away from the screen edge.
pub fn spot(area: &Area, roof: f64) -> Point {
    let x = if area.side > 0 {
        area.left + INSET + R
    } else {
        area.right - INSET - R
    };
    Point { x, y: roof - RISE + R }
}

/// Center of the cross: right beside the note, inside the room so that it never lies over the desktop.
pub fn exit_spot(area: &Area, roof: f64) -> Point {
    let note = spot(area, roof);
    let step = R + GAP + SMALL_R;
    Point {
        x: if area.side > 0 { note.x + step } else { note.x - step },
        y: roof - RISE + SMALL_R,
    }
}

pub struct CornerButton {
    /// Own group so that the button lies above the pets.
    group: Group,
    layer: Layer,
    radius: f64,
    icon: &'static str,
    icon_size: f32,
    center: Option<Point>,
    hot: bool,
    /// Last drawing: hot, panel open, screen pixels per CSS pixel.
    drawn: Option<(bool, bool, f64)>,
}

impl CornerButton {
    /// The note that opens the panel.
    pub fn note(gfx: &Gfx) -> Result<Self> {
        Self::new(gfx, R, NOTE, 13.0)
    }

    /// The cross that leaves the music corner or ends a focus session.
    pub fn exit(gfx: &Gfx) -> Result<Self> {
        Self::new(gfx, SMALL_R, CROSS, 9.0)
    }

    /// Ends a rest early.
    pub fn skip(gfx: &Gfx) -> Result<Self> {
        Self::new(gfx, SMALL_R, SKIP, 9.0)
    }

    fn new(gfx: &Gfx, radius: f64, icon: &'static str, icon_size: f32) -> Result<Self> {
        let group = gfx.group()?;
        let mut layer = gfx.layer(Some(&group))?;
        layer.set_visible(false)?;
        Ok(Self {
            group,
            layer,
            radius,
            icon,
            icon_size,
            center: None,
            hot: false,
            drawn: None,
        })
    }

    /// Center while the button is on screen.
    pub fn center(&self) -> Option<Point> {
        self.center
    }

    /// `point` (CSS pixels of the overlay) is on the button.
    pub fn hit(&self, point: Point) -> bool {
        self.center
            .is_some_and(|c| (point.x - c.x).hypot(point.y - c.y) <= self.radius + 1.0)
    }

    /// The cursor is on the button. Returns whether that changed.
    pub fn set_hot(&mut self, hot: bool) -> bool {
        std::mem::replace(&mut self.hot, hot) != hot
    }

    /// Puts the button at `center` (`spot`, `exit_spot`), `None` hides it. `on`: the panel is open.
    pub fn place(&mut self, gfx: &Gfx, center: Option<Point>, on: bool, px: f64) -> Result<()> {
        let Some(at) = center else {
            if self.center.take().is_some() {
                self.hot = false;
                self.layer.set_visible(false)?;
            }
            return Ok(());
        };
        if self.center.is_none() {
            gfx.raise(&self.group)?;
            self.layer.set_visible(true)?;
            gfx.fade_in(&self.layer, FADE_SECONDS)?;
        }
        self.center = Some(at);
        let size = 2.0 * self.radius;
        let resized = self.layer.resize(
            gfx,
            (size * px).ceil() as u32,
            ((size + f64::from(SHADOW)) * px).ceil() as u32,
        )?;
        let next = (self.hot, on, px);
        if resized || self.drawn != Some(next) {
            self.drawn = Some(next);
            self.draw(next)?;
        }
        self.layer.move_to(
            (js_round(at.x - self.radius) * px).round() as f32,
            (js_round(at.y - self.radius) * px).round() as f32,
        )
    }

    fn draw(&self, (hot, on, px): (bool, bool, f64)) -> Result<()> {
        let (k, r, icon) = (px as f32, self.radius as f32, self.icon_size);
        self.layer.draw(|canvas| {
            canvas.transform(&scale(k, k));
            let circle = |cy: f32, radius: f32| D2D1_ELLIPSE {
                point: point(r, cy),
                radiusX: radius,
                radiusY: radius,
            };
            let shadow = canvas.brush(Color::rgba(42, 35, 64, 0.35))?;
            let ink = canvas.brush(INK)?;
            let fill = canvas.brush(if hot {
                HOT
            } else if on {
                ON
            } else {
                PAPER
            })?;
            unsafe {
                canvas.dc.FillEllipse(&circle(r + SHADOW, r), &shadow);
                canvas.dc.FillEllipse(&circle(r, r), &ink);
                canvas.dc.FillEllipse(&circle(r, r - BORDER), &fill);
            }
            // The icon is placed in screen pixels to stay sharp.
            canvas.reset();
            canvas.svg(self.icon, (r - icon / 2.0) * k, (r - icon / 2.0) * k, icon * k)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::music::layout;

    #[test]
    fn sits_at_the_inner_top_of_the_room_below_the_panel() {
        for scale in [0.5, 1.0, 2.0] {
            for side in [-1, 1] {
                let area = layout(side, 0.0, 1000.0, 700.0, 60.0 * scale, scale);
                let roof = crate::music_corner::roof(&area);
                let at = spot(&area, roof);
                assert!(at.x - R >= area.left && at.x + R <= area.right);
                assert!(at.y + R + f64::from(SHADOW) <= area.floor);
                assert!(
                    (at.x - area.spot).abs() > 30.0 * scale,
                    "not over the middle of the pet"
                );
                let bounds = crate::sim::terrain::Bounds {
                    left: 0.0,
                    right: 1000.0,
                    top: 0.0,
                    floor: 700.0,
                };
                let panel = crate::music_panel::spot(area.left, area.right, roof, &bounds);
                assert!(
                    panel.y + crate::music_panel::HEIGHT < at.y - R,
                    "the panel does not cover it"
                );
                let exit = exit_spot(&area, roof);
                assert!(
                    exit.x - SMALL_R >= area.left && exit.x + SMALL_R <= area.right,
                    "inside the room"
                );
                assert!(exit.y + SMALL_R <= area.floor && panel.y + crate::music_panel::HEIGHT < exit.y - SMALL_R);
                assert!(
                    (exit.x - at.x).abs() > R + SMALL_R + 2.0,
                    "the two buttons do not touch"
                );
            }
        }
    }
}
