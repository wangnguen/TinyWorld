//! The card with the work and its result. It stands in the free room of the taskbar, in a small window of its own like the
//! strip with the load of the computer, where it covers nothing. Without such room it stands on the ground.

use super::layout::CROSS;
use super::{BUSY, FAINT, HOT, Hit, INK, PAPER, Pen, Picture, SOFT, icons, one_line, paint, tile};
use crate::gfx::{Color, Gfx, Layer};
use crate::sim::Rect;
use crate::strip_window::StripWindow;
use anyhow::Result;
use std::time::{Duration, Instant};
use tinyworld_backend::files::Kind;
use tinyworld_backend::geometry::PhysicalRect;
use windows::Win32::Graphics::DirectComposition::IDCompositionTarget;

/// How often to look whether the taskbar covers it.
const LOOK_AGAIN: Duration = Duration::from_millis(500);
const FADE_SECONDS: f32 = 0.14;
/// Below this there is only room for one line.
const LOW: f64 = 36.0;
const TILE: f32 = 28.0;
const TEXT_AT: f32 = 46.0;
const BAR: (f32, f32) = (112.0, 5.0);

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub kind: Kind,
    pub sign: Sign,
    pub title: String,
    pub text: String,
    /// It can be stopped or put away.
    pub cross: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sign {
    /// How far the work is, from 0 to 1.
    Part(f32),
    /// Nobody knows: something runs along the bar, and is here now.
    Runs(f32),
    Check,
    Alert,
}

/// Where the card is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub area: Rect,
    /// `None`: on the ground.
    pub shelf: Option<Shelf>,
}

/// The taskbar it stands in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shelf {
    pub id: isize,
    /// `Spot::area` in pixels of the desktop.
    pub on_desktop: PhysicalRect,
    /// Windows shows it in light colors.
    pub light: bool,
}

type Drawn = (Card, Option<Hit>, Option<bool>, (f64, f64), f64);

pub struct CardLayer {
    ground: Layer,
    window: Option<Window>,
    drawn: Option<Drawn>,
    /// Something else to draw with than last time.
    stale: bool,
}

struct Window {
    /// Goes before the window, and while the graphics device is made again.
    drawn: Option<(Layer, IDCompositionTarget)>,
    window: StripWindow,
    look: Instant,
    shown: bool,
}

impl CardLayer {
    pub fn new(ground: Layer) -> Self {
        Self {
            ground,
            window: None,
            drawn: None,
            stale: false,
        }
    }

    /// Before the graphics device is made again: lets go of the window in the taskbar.
    pub fn release(&mut self) {
        if let Some(window) = &mut self.window {
            window.drawn = None;
        }
    }

    /// The same on a new graphics device.
    pub fn rebuilt(mut self, ground: Layer) -> Self {
        self.release();
        Self {
            ground,
            drawn: None,
            ..self
        }
    }

    /// It is drawn again, but does not come in again.
    pub fn forget(&mut self) {
        self.stale = true;
    }

    pub fn place(
        &mut self,
        gfx: &Gfx,
        shown: Option<(&Card, Spot, Option<Hit>)>,
        picture: Option<&mut Picture>,
        px: f64,
    ) -> Result<()> {
        let Some((card, spot, hot)) = shown else {
            self.drawn = None;
            self.hide_window();
            return self.ground.set_visible(false);
        };
        let layer = match spot.shelf {
            Some(shelf) => {
                self.ground.set_visible(false)?;
                // The window can go with a taskbar that is gone.
                if self.window.as_ref().is_some_and(|window| !window.window.alive()) {
                    self.window = None;
                }
                let window = match &mut self.window {
                    Some(window) => window,
                    empty => empty.insert(Window {
                        drawn: None,
                        window: StripWindow::new()?,
                        look: Instant::now(),
                        shown: false,
                    }),
                };
                if window.drawn.is_none() {
                    window.drawn = Some(gfx.window_layer(window.window.hwnd())?);
                    self.drawn = None;
                }
                window.window.belong_to(shelf.id);
                window.window.place(shelf.on_desktop);
                &mut window.drawn.as_mut().expect("made above").0
            }
            None => {
                self.hide_window();
                &mut self.ground
            }
        };
        let size = (spot.area.width, spot.area.height);
        let next = (card.clone(), hot, spot.shelf.map(|shelf| shelf.light), size, px);
        let pixels = |css: f64| (css * px).round() as u32;
        let resized = layer.resize(gfx, pixels(size.0), pixels(size.1))?;
        let fresh = self.drawn.is_none();
        if std::mem::take(&mut self.stale) || resized || self.drawn.as_ref() != Some(&next) {
            draw(gfx, layer, &next, picture)?;
            self.drawn = Some(next);
        }
        if spot.shelf.is_none() {
            let bottom = ((spot.area.y + spot.area.height) * px).round() as f32;
            layer.move_to((spot.area.x * px).round() as f32, bottom - layer.height as f32)?;
        }
        layer.set_visible(true)?;
        if fresh {
            gfx.fade_in(layer, FADE_SECONDS)?;
        }
        if let Some(window) = self.window.as_mut().filter(|_| spot.shelf.is_some()) {
            if !std::mem::replace(&mut window.shown, true) {
                window.window.set_visible(true);
            }
            if window.look.elapsed() >= LOOK_AGAIN {
                window.look = Instant::now();
                if window.window.covered() {
                    window.window.raise();
                }
            }
        }
        Ok(())
    }

    fn hide_window(&mut self) {
        if let Some(window) = &mut self.window
            && std::mem::take(&mut window.shown)
        {
            window.window.set_visible(false);
        }
    }
}

fn draw(gfx: &Gfx, layer: &Layer, next: &Drawn, picture: Option<&mut Picture>) -> Result<()> {
    let (card, hot, light, size, px) = next;
    let k = *px as f32;
    let (w, h) = (size.0 as f32, size.1 as f32);
    let on_dark = *light == Some(false);
    let (ink, soft) = if on_dark {
        (Color::hex(0xf2f5ff, 1.0), Color::hex(0xc3cfee, 1.0))
    } else {
        (INK, SOFT)
    };
    let room = (w - TEXT_AT - CROSS as f32) * k;
    let title = one_line(gfx, &card.title, &gfx.text_format(12.5 * k, 600, 16.0 * k)?, room)?.0;
    let small = gfx.text_format(11.5 * k, 500, 15.0 * k)?;
    let text = one_line(gfx, &card.text, &small, room)?.0;
    let bitmap = picture.map(|picture| picture.bitmap(gfx)).transpose()?;
    layer.draw(|canvas| {
        let pen = Pen {
            canvas,
            k,
            at: (0.0, 0.0),
        };
        let (ink, soft) = (paint(canvas, ink)?, paint(canvas, soft)?);
        let opens = card.sign == Sign::Check && matches!(hot, Some(Hit::Card));
        match light {
            None => {
                pen.fill_rounded((0.0, 0.0, w, h + 12.0), 8.0, &paint(canvas, INK)?);
                let fill = paint(canvas, if opens { HOT } else { PAPER })?;
                pen.fill_rounded((2.0, 2.0, w - 4.0, h + 12.0), 6.0, &fill);
            }
            // Like a button of the taskbar.
            Some(light) => {
                let back = match (light, opens) {
                    (false, false) => Color::hex(0xffffff, 0.06),
                    (false, true) => Color::hex(0xffffff, 0.13),
                    (true, false) => Color::hex(0xffffff, 0.45),
                    (true, true) => Color::hex(0xffffff, 0.8),
                };
                pen.fill_rounded((1.0, 3.0, w - 2.0, h - 6.0), 5.0, &paint(canvas, back)?);
            }
        }
        let middle = h / 2.0;
        let side = TILE.min(h - 10.0);
        tile(&pen, bitmap.as_ref(), card.kind, (9.0, middle - side / 2.0, side))?;
        let mark = match card.sign {
            Sign::Check => Some(icons::CHECK),
            Sign::Alert => Some(icons::ALERT),
            _ => None,
        };
        if let Some(mark) = mark {
            pen.svg(mark, 9.0 + side - 9.0, middle + side / 2.0 - 11.0, 15.0)?;
        }
        let low = f64::from(h) < LOW;
        let (first, second) = if low {
            (0.0, middle - 7.5)
        } else {
            (middle - 17.0, middle + 1.0)
        };
        if !low {
            pen.text(&title, TEXT_AT, first, &ink);
        }
        let run = match card.sign {
            Sign::Part(part) => Some((0.0, part.clamp(0.0, 1.0))),
            Sign::Runs(at) => Some(((at * 1.3 - 0.3).max(0.0), (at * 1.3).min(1.0))),
            _ => None,
        };
        if let Some((from, to)) = run {
            let y = second + 5.5;
            let track = if on_dark {
                Color::hex(0xffffff, 0.22)
            } else {
                Color { a: 0.14, ..INK }
            };
            pen.fill_rounded((TEXT_AT, y, BAR.0, BAR.1), BAR.1 / 2.0, &paint(canvas, track)?);
            let fill = paint(canvas, if on_dark { Color::hex(0xb9a2ff, 1.0) } else { BUSY })?;
            let long = ((to - from) * BAR.0).max(BAR.1);
            let left = (TEXT_AT + from * BAR.0).min(TEXT_AT + BAR.0 - long);
            pen.fill_rounded((left, y, long, BAR.1), BAR.1 / 2.0, &fill);
            pen.text(&text, TEXT_AT + BAR.0 + 8.0, second, &soft);
        } else {
            pen.text(&text, TEXT_AT, second, &soft);
        }
        if card.cross {
            let (x, on) = (w - CROSS as f32 / 2.0 - 1.0, *hot == Some(Hit::Cross));
            if on {
                let spot = if on_dark {
                    Color::hex(0xffffff, 0.16)
                } else {
                    Color { a: 0.12, ..INK }
                };
                pen.fill_rounded((x - 11.0, middle - 11.0, 22.0, 22.0), 4.0, &paint(canvas, spot)?);
            }
            let line = if on {
                ink.clone()
            } else if on_dark {
                soft.clone()
            } else {
                paint(canvas, FAINT)?
            };
            for (a, b) in [((-4.0, -4.0), (4.0, 4.0)), ((4.0, -4.0), (-4.0, 4.0))] {
                let end = |(dx, dy): (f32, f32)| pen.point(x + dx, middle + dy);
                canvas.line(end(a), end(b), &line, 1.7 * k);
            }
        }
        Ok(())
    })
}
