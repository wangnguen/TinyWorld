//! The boxes that come up from the ground while files are held over a pet, one for each thing it can do with them.

use super::layout::{BOX, FLAP, Row, TAG};
use super::{HOT, INK, PAPER, Part, Pen, icons, one_line, paint};
use crate::gfx::{Color, Gfx, Layer};
use anyhow::Result;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER;

const FRONT: Color = Color::hex(0xe9bf88, 1.0);
const FLAPS: Color = Color::hex(0xd3a066, 1.0);
const INSIDE: Color = Color::hex(0x8a5d33, 1.0);
const TAPE: Color = Color::hex(0xfff1cf, 0.85);
/// The picture with words below it, and by itself.
const ICON: (f32, f32) = (17.0, 28.0);

/// What there is to show.
pub struct Boxes<'a> {
    pub row: &'a Row,
    pub parts: &'a [Part],
    /// Below the files.
    pub hot: Option<usize>,
    /// Got the files and is closed.
    pub shut: Option<usize>,
    /// How far each is out of the ground, from 0 to 1.
    pub up: Vec<f64>,
}

#[derive(PartialEq)]
struct Drawn {
    parts: Vec<Part>,
    row: Row,
    hot: Option<usize>,
    shut: Option<usize>,
    up: Vec<f64>,
    px: f64,
}

pub struct BoxLayer {
    layer: Layer,
    drawn: Option<Drawn>,
}

impl BoxLayer {
    pub fn new(layer: Layer) -> Self {
        Self { layer, drawn: None }
    }

    pub fn place(&mut self, gfx: &Gfx, boxes: Option<&Boxes>, px: f64) -> Result<()> {
        let Some(boxes) = boxes.filter(|boxes| boxes.up.iter().any(|up| *up > 0.0)) else {
            self.drawn = None;
            return self.layer.set_visible(false);
        };
        let whole = boxes.row.whole();
        let next = Drawn {
            parts: boxes.parts.to_vec(),
            row: boxes.row.clone(),
            hot: boxes.hot,
            shut: boxes.shut,
            up: boxes.up.clone(),
            px,
        };
        let size = |css: f64| (css * px).round() as u32;
        let resized = self.layer.resize(gfx, size(whole.width), size(whole.height))?;
        if resized || self.drawn.as_ref() != Some(&next) {
            self.draw(gfx, &next, whole.x)?;
            self.drawn = Some(next);
        }
        // The lower edge of the layer is the ground: what is not out yet ends there.
        let bottom = (boxes.row.base * px).round();
        self.layer
            .move_to((whole.x * px).round() as f32, bottom as f32 - self.layer.height as f32)?;
        self.layer.set_visible(true)
    }

    fn draw(&self, gfx: &Gfx, next: &Drawn, from: f64) -> Result<()> {
        let (k, row) = (next.px as f32, &next.row);
        // Everything on a box grows with it.
        let big = k * row.size as f32;
        let (w, h) = (BOX.0 as f32, BOX.1 as f32);
        let format = gfx.text_format(10.2 * big, 600, 11.5 * big)?;
        let mut labels = Vec::with_capacity(next.parts.len());
        for part in next.parts.iter().filter(|_| row.has_words()) {
            let (label, _, height) = gfx.layout(&part.label, &format, (w - 6.0) * big)?;
            // SAFETY: takes a plain value.
            unsafe { label.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)? };
            labels.push((label, height / big));
        }
        let tag = match next.hot.filter(|_| !row.has_words()) {
            Some(hot) => {
                let format = gfx.text_format(11.0 * k, 600, 15.0 * k)?;
                Some((hot, one_line(gfx, &next.parts[hot].label, &format, 100.0 * k)?))
            }
            None => None,
        };
        self.layer.draw(|canvas| {
            let ink = paint(canvas, INK)?;
            let (flaps, dark, tape) = (canvas.brush(FLAPS)?, canvas.brush(INSIDE)?, canvas.brush(TAPE)?);
            let (front, hot) = (canvas.brush(FRONT)?, canvas.brush(HOT)?);
            for (i, part) in next.parts.iter().enumerate() {
                let (Some(left), Some(up)) = (row.lefts.get(i), next.up.get(i)) else {
                    continue;
                };
                let down = (1.0 - *up as f32) * (h + FLAP as f32);
                let pen = Pen {
                    canvas,
                    k: big,
                    at: (
                        (*left - from) as f32 * k / big,
                        (self.layer.height as f32 / big) - h + down,
                    ),
                };
                let on = next.hot == Some(i);
                if next.shut == Some(i) {
                    pen.fill_rect((0.0, 0.0, w, h + 4.0), &ink);
                    pen.fill_rect((2.0, 2.0, w - 4.0, h), &front);
                    pen.fill_rect((-3.0, -4.0, w + 6.0, 11.0), &ink);
                    pen.fill_rect((-1.0, -2.0, w + 2.0, 7.0), &flaps);
                    pen.fill_rect((w / 2.0 - 7.0, -2.0, 14.0, 7.0), &tape);
                } else {
                    let shape = |points: &[(f32, f32)]| {
                        let points: Vec<_> = points.iter().map(|&(x, y)| pen.point(x, y)).collect();
                        gfx.polygon(&points)
                    };
                    // The far edge inside, the front, and a flap to each side.
                    canvas.fill(
                        &shape(&[(1.0, 1.0), (9.0, -8.0), (w - 9.0, -8.0), (w - 1.0, 1.0)])?,
                        &ink,
                    );
                    canvas.fill(
                        &shape(&[(5.0, 1.0), (10.0, -6.0), (w - 10.0, -6.0), (w - 5.0, 1.0)])?,
                        &dark,
                    );
                    pen.fill_rect((0.0, 0.0, w, h + 4.0), &ink);
                    pen.fill_rect((2.0, 2.0, w - 4.0, h), if on { &hot } else { &front });
                    for side in [false, true] {
                        let x = |x: f32| if side { w - x } else { x };
                        let outer = [(x(0.0), 2.0), (x(-4.0), -12.0), (x(18.0), -12.0), (x(26.0), 2.0)];
                        let inner = [(x(1.8), 0.0), (x(-1.4), -10.0), (x(16.6), -10.0), (x(22.4), 0.0)];
                        canvas.fill(&shape(&outer)?, &ink);
                        canvas.fill(&shape(&inner)?, if on { &hot } else { &flaps });
                    }
                }
                let icon = if labels.is_empty() { ICON.1 } else { ICON.0 };
                let Some((label, height)) = labels.get(i) else {
                    pen.svg(icons::slot(part.slot), (w - icon) / 2.0, (h - icon) / 2.0 + 1.0, icon)?;
                    continue;
                };
                // One or two lines below the picture, all of it in the middle.
                let top = (h - icon - 2.0 - height) / 2.0 + 1.0;
                pen.svg(icons::slot(part.slot), (w - icon) / 2.0, top, icon)?;
                pen.text(label, 3.0, top + icon + 2.0, &ink);
            }
            if let Some((hot, (label, width, _))) = &tag {
                let (width, whole) = (width / k + 14.0, self.layer.width as f32 / k);
                let x = ((row.middle(*hot) - from) as f32 - width / 2.0).clamp(0.0, (whole - width).max(0.0));
                let pen = Pen {
                    canvas,
                    k,
                    at: (x, 0.0),
                };
                let height = TAG.0 as f32 - 4.0;
                pen.fill_rounded((0.0, 0.0, width, height), 5.0, &ink);
                pen.fill_rounded((1.5, 1.5, width - 3.0, height - 3.0), 3.5, &paint(canvas, PAPER)?);
                pen.text(label, 7.0, 2.5, &ink);
            }
            Ok(())
        })
    }
}
