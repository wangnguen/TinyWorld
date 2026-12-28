//! The sheet of paper beside a pet: everything it can do with the files, the plan for a folder, the pictures along a video
//! or the sizes it can get. It comes up from the ground and goes down again.

use super::layout::{self, FILM, GROUP_ROW, HEAD, JOB_ROW, NARROW, PAD, SCALE, SECRET, TURN, WIDE};
use super::{BUSY, FAINT, HOT, Hit, INK, LINE, PAPER, Part, Pen, Picture, SOFT, icons, one_line, paint, tile};
use crate::gfx::{Color, Gfx, Layer, rect};
use crate::sim::{Point, Rect};
use anyhow::Result;
use std::time::Instant;
use tinyworld_backend::files::{Group, Kind};
use windows::Win32::Graphics::Direct2D::{D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, ID2D1Bitmap1};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;

const RISE: f64 = 0.24;
const SINK: f64 = 0.16;
/// Room for the names and the numbers of the groups.
const NAMES: f32 = 84.0;
const COUNTS: f32 = 32.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub kind: Kind,
    pub title: String,
    pub text: String,
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Jobs(Vec<Part>),
    /// How small a video can get, with more to say about each.
    Sizes(Vec<Part>),
    /// The plan for a folder.
    Groups(Vec<Group>, Choice),
    /// The pictures along a video, of which the part between these two stays (from 0 to 1).
    Film(f64, f64, Choice),
    /// Any size for a video.
    Size(Size, Choice),
    /// A picture after this many quarter turns to the right.
    Turn(u32, Choice),
    /// The things that stand out of a picture, with a bit for each that stays.
    Things(u32, Choice),
    /// A password is typed, and whether its letters show.
    Secret(bool, Choice),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Size {
    /// Where the handle is on the line, from 0 to 1.
    pub at: f64,
    /// The size it stands for, and what the video is like then.
    pub text: String,
    pub note: String,
    /// Sizes along the line, from its beginning to its end.
    pub marks: Vec<(f64, String)>,
}

/// The buttons below.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub go: String,
    /// `go` would change something.
    pub ready: bool,
    pub leave: String,
}

impl Sheet {
    pub fn size(&self) -> (f64, f64) {
        match &self.body {
            Body::Jobs(parts) => (NARROW, layout::sheet_height(parts.len() as f64 * JOB_ROW, false)),
            Body::Sizes(parts) => (WIDE, layout::sheet_height(parts.len() as f64 * JOB_ROW, false)),
            Body::Size(..) => (WIDE, layout::sheet_height(SCALE, true)),
            Body::Groups(groups, _) => (WIDE, layout::sheet_height(groups.len() as f64 * GROUP_ROW, true)),
            Body::Film(..) => (WIDE, layout::sheet_height(FILM + 10.0, true)),
            Body::Secret(..) => (WIDE, layout::sheet_height(SECRET, true)),
            Body::Turn(..) | Body::Things(..) => (WIDE, layout::sheet_height(TURN + 10.0, true)),
        }
    }

    pub fn hit(&self, area: &Rect, point: Point) -> Option<Hit> {
        if !layout::inside(area, point) {
            return None;
        }
        if let Body::Jobs(parts) | Body::Sizes(parts) = &self.body {
            let row = (point.y - layout::body(area).y) / JOB_ROW;
            let on = row >= 0.0 && row < parts.len() as f64;
            return Some(if on { Hit::Row(row as usize) } else { Hit::Paper });
        }
        if let Body::Turn(..) = self.body {
            let sides = layout::turns(area).1;
            if let Some(side) = sides.iter().position(|side| layout::inside(side, point)) {
                return Some(Hit::Turn(side == 1));
            }
        }
        if matches!(self.body, Body::Secret(..)) && layout::inside(&layout::secret(area).1, point) {
            return Some(Hit::Eye);
        }
        let slides = match self.body {
            Body::Film(..) => layout::on_film(area, point),
            Body::Size(..) => layout::on_scale(area, point),
            _ => false,
        };
        let [go, leave] = layout::buttons(area);
        Some(if layout::inside(&go, point) {
            Hit::Go
        } else if layout::inside(&leave, point) {
            Hit::Leave
        } else if slides {
            Hit::Slide
        } else {
            Hit::Paper
        })
    }
}

/// A text with its width and its height.
type Line = (IDWriteTextLayout, f32, f32);
type Drawn = (Sheet, Rect, Option<Hit>, f64, f64);

pub struct SheetLayer {
    layer: Layer,
    drawn: Option<Drawn>,
    /// When it began to come up, or to go down.
    since: Option<Instant>,
    leaves: bool,
}

impl SheetLayer {
    pub fn new(layer: Layer) -> Self {
        Self {
            layer,
            drawn: None,
            since: None,
            leaves: false,
        }
    }

    pub fn moves(&self) -> bool {
        let time = if self.leaves { SINK } else { RISE };
        // One more picture after the end.
        self.since
            .is_some_and(|since| since.elapsed().as_secs_f64() < time + 0.05)
    }

    /// Something else to draw with than last time.
    pub fn forget(&mut self) {
        if let Some((.., px)) = &mut self.drawn {
            *px = 0.0;
        }
    }

    pub fn place(
        &mut self,
        gfx: &Gfx,
        shown: Option<(Sheet, Rect, Option<Hit>)>,
        picture: Option<&mut Picture>,
        film: &mut [Picture],
        px: f64,
    ) -> Result<()> {
        if shown.is_some() == (self.since.is_none() || self.leaves) {
            if shown.is_none() && self.drawn.is_none() {
                return Ok(());
            }
            self.since = Some(Instant::now());
            self.leaves = shown.is_none();
        }
        let passed = self.since.map_or(0.0, |since| since.elapsed().as_secs_f64());
        let part = (passed / if self.leaves { SINK } else { RISE }).min(1.0);
        let up = if self.leaves {
            1.0 - part * part
        } else {
            1.0 - (1.0 - part).powi(3)
        };
        // On its way down it still says what it said.
        let shown = shown.or_else(|| self.drawn.take().map(|(sheet, area, ..)| (sheet, area, None)));
        let Some((sheet, area, hot)) = shown.filter(|_| up > 0.0) else {
            (self.drawn, self.since, self.leaves) = (None, None, false);
            return self.layer.set_visible(false);
        };
        let size = |css: f64| (css * px).round() as u32;
        let resized = self.layer.resize(gfx, size(area.width), size(area.height))?;
        let next = (sheet, area, hot, up, px);
        if resized || self.drawn.as_ref() != Some(&next) {
            self.draw(gfx, &next, picture, film)?;
        }
        self.drawn = Some(next);
        let bottom = ((area.y + area.height) * px).round() as f32;
        self.layer
            .move_to((area.x * px).round() as f32, bottom - self.layer.height as f32)?;
        self.layer.set_visible(true)
    }

    fn draw(&self, gfx: &Gfx, next: &Drawn, picture: Option<&mut Picture>, film: &mut [Picture]) -> Result<()> {
        let (sheet, area, hot, up, px) = next;
        let k = *px as f32;
        let (w, h, pad) = (area.width as f32, area.height as f32, PAD as f32);
        let whole = Rect {
            x: 0.0,
            y: 0.0,
            ..*area
        };
        let body = layout::body(&whole).y as f32;
        let bold = gfx.text_format(12.5 * k, 600, 17.0 * k)?;
        let plain = gfx.text_format(11.0 * k, 400, 15.0 * k)?;
        let room = (w - 56.0 - pad) * k;
        let title = one_line(gfx, &sheet.title, &gfx.text_format(13.0 * k, 600, 17.0 * k)?, room)?.0;
        let text = one_line(gfx, &sheet.text, &plain, room)?.0;
        let bitmap = picture.map(|picture| picture.bitmap(gfx)).transpose()?;

        let mut jobs = Vec::new();
        let mut rows = Vec::new();
        let mut choices = Vec::new();
        let mut shots = Vec::new();
        let mut sizes = Vec::new();
        match &sheet.body {
            Body::Jobs(parts) | Body::Sizes(parts) => {
                for part in parts {
                    let label = one_line(gfx, &part.label, &bold, room)?;
                    let left = room - label.1 - 8.0 * k;
                    jobs.push((part, label.0, one_line(gfx, &part.note, &plain, left)?));
                }
            }
            Body::Groups(groups, _) => {
                let left = w - 2.0 * pad - NAMES - COUNTS - 10.0;
                for group in groups {
                    rows.push((
                        one_line(gfx, &group.name, &bold, NAMES * k)?.0,
                        one_line(gfx, &group.count.to_string(), &bold, COUNTS * k)?,
                        one_line(gfx, &group.some.join(", "), &plain, left * k)?.0,
                    ));
                }
            }
            Body::Film(..) | Body::Turn(..) | Body::Things(..) => {
                for picture in film.iter_mut() {
                    shots.push(picture.bitmap(gfx)?);
                }
            }
            Body::Secret(..) => {}
            Body::Size(size, _) => {
                let large = gfx.text_format(17.0 * k, 600, 22.0 * k)?;
                sizes.push(one_line(gfx, &size.text, &large, 130.0 * k)?);
                sizes.push(one_line(gfx, &size.note, &plain, 80.0 * k)?);
                for (_, mark) in &size.marks {
                    sizes.push(one_line(gfx, mark, &plain, 80.0 * k)?);
                }
            }
        }
        if let Body::Groups(_, choice)
        | Body::Film(_, _, choice)
        | Body::Size(_, choice)
        | Body::Turn(_, choice)
        | Body::Things(_, choice)
        | Body::Secret(_, choice) = &sheet.body
        {
            let [go, leave] = layout::buttons(&whole);
            for (button, text, hit, ready) in [
                (go, &choice.go, Hit::Go, choice.ready),
                (leave, &choice.leave, Hit::Leave, true),
            ] {
                choices.push((button, one_line(gfx, text, &bold, button.width as f32 * k)?, hit, ready));
            }
        }
        self.layer.draw(|canvas| {
            let pen = Pen {
                canvas,
                k,
                at: (0.0, (1.0 - *up as f32) * h),
            };
            let (ink, soft, faint) = (canvas.brush(INK)?, canvas.brush(SOFT)?, canvas.brush(FAINT)?);
            let (light, line) = (paint(canvas, HOT)?, paint(canvas, LINE)?);
            // It goes on below the ground.
            pen.fill_rounded((0.0, 0.0, w, h + 12.0), 7.0, &ink);
            pen.fill_rounded((2.0, 2.0, w - 4.0, h + 12.0), 5.0, &paint(canvas, PAPER)?);
            tile(&pen, bitmap.as_ref(), sheet.kind, (pad, 9.0, 32.0))?;
            pen.text(&title, 54.0, 8.0, &ink);
            pen.text(&text, 54.0, 25.0, &soft);
            let mut x = 2.0;
            while x < w - 2.0 {
                pen.fill_rect((x, HEAD as f32, 5.0_f32.min(w - 2.0 - x), 1.5), &line);
                x += 9.0;
            }
            for (i, (part, label, (note, width, _))) in jobs.iter().enumerate() {
                let y = body + i as f32 * JOB_ROW as f32;
                if *hot == Some(Hit::Row(i)) && !part.idle {
                    pen.fill_rect((2.0, y, w - 4.0, JOB_ROW as f32), &light);
                }
                pen.svg(icons::slot(part.slot), 19.0, y + 5.0, 18.0)?;
                pen.text(label, 54.0, y + 5.0, if part.idle { &faint } else { &ink });
                pen.text(
                    note,
                    w - pad - width / k,
                    y + 7.0,
                    if part.idle { &faint } else { &soft },
                );
            }
            for (i, (name, (count, width, _), some)) in rows.iter().enumerate() {
                let y = body + i as f32 * GROUP_ROW as f32 + 2.0;
                pen.text(name, pad, y, &ink);
                // Numbers end at the same place.
                pen.text(count, pad + NAMES + COUNTS - width / k, y, &ink);
                pen.text(some, pad + NAMES + COUNTS + 10.0, y + 1.0, &soft);
            }
            if let Body::Film(from, to, _) = &sheet.body {
                draw_film(&pen, &shots, (*from as f32, *to as f32), &layout::film(&whole))?;
            }
            if let Body::Turn(turns, _) = &sheet.body {
                let (place, sides) = layout::turns(&whole);
                if let Some(bitmap) = shots.get(*turns as usize) {
                    draw_whole(&pen, bitmap, &place)?;
                }
                for (side, icon, hit) in [(sides[0], icons::LEFT, false), (sides[1], icons::RIGHT, true)] {
                    let (x, y, s) = (side.x as f32, side.y as f32, side.width as f32);
                    let white = paint(canvas, Color::hex(0xffffff, 1.0))?;
                    pen.fill_rounded((x, y, s, s), 8.0, &ink);
                    let fill = if *hot == Some(Hit::Turn(hit)) { &light } else { &white };
                    pen.fill_rounded((x + 1.5, y + 1.5, s - 3.0, s - 3.0), 6.5, fill);
                    pen.svg(icon, x + s / 2.0 - 11.0, y + s / 2.0 - 11.0, 22.0)?;
                }
            }
            if let Body::Secret(seen, _) = &sheet.body {
                let (field, eye) = layout::secret(&whole);
                let (x, y, fw, fh) = (field.x as f32, field.y as f32, field.width as f32, field.height as f32);
                pen.fill_rounded((x, y, fw, fh), 6.0, &ink);
                // The window for the letters is as white.
                let white = paint(canvas, Color::hex(0xffffff, 1.0))?;
                pen.fill_rounded((x + 1.5, y + 1.5, fw - 3.0, fh - 3.0), 4.5, &white);
                let (ex, ew) = (eye.x as f32, eye.width as f32);
                if *hot == Some(Hit::Eye) {
                    pen.fill_rounded((ex + 1.0, y + 3.0, ew - 4.0, fh - 6.0), 4.0, &light);
                }
                let icon = if *seen { icons::EYE } else { icons::NO_EYE };
                pen.svg(icon, ex + ew / 2.0 - 10.0, y + fh / 2.0 - 9.0, 18.0)?;
            }
            if let Body::Things(keep, _) = &sheet.body {
                draw_things(&pen, &shots, *keep, *hot, &layout::things(&whole))?;
            }
            if let (Body::Size(size, _), [text, note, marks @ ..]) = (&sheet.body, &sizes[..]) {
                pen.text(&text.0, layout::scale(&whole).x as f32, body + 1.0, &ink);
                let end = layout::scale(&whole);
                pen.text(&note.0, (end.x + end.width) as f32 - note.1 / k, body + 7.0, &soft);
                draw_scale(&pen, size, marks, &end)?;
            }
            for (button, (text, width, _), hit, ready) in &choices {
                let (x, y, bw, bh) = (
                    button.x as f32,
                    button.y as f32,
                    button.width as f32,
                    button.height as f32,
                );
                let fill = match hit {
                    _ if !ready => &line,
                    hit if *hot == Some(*hit) => &light,
                    Hit::Go => &paint(canvas, Color::hex(0xd9c8ff, 1.0))?,
                    _ => &paint(canvas, Color::hex(0xffffff, 1.0))?,
                };
                pen.fill_rounded((x, y, bw, bh), 6.0, &ink);
                pen.fill_rounded((x + 1.5, y + 1.5, bw - 3.0, bh - 3.0), 4.5, fill);
                pen.text(
                    text,
                    x + (bw - width / k) / 2.0,
                    y + 5.0,
                    if *ready { &ink } else { &faint },
                );
            }
            Ok(())
        })
    }
}

/// All of a picture, as large as it fits in there.
fn draw_whole(pen: &Pen, bitmap: &ID2D1Bitmap1, area: &Rect) -> Result<()> {
    // SAFETY: only asks for its size.
    let size = unsafe { bitmap.GetPixelSize() };
    let (bw, bh) = (size.width.max(1) as f32, size.height.max(1) as f32);
    let (x, y, side) = (area.x as f32, area.y as f32, area.width as f32);
    let zoom = (side - 4.0) / bw.max(bh);
    let (w, h) = (bw * zoom, bh * zoom);
    let (left, top) = (x + (side - w) / 2.0, y + (side - h) / 2.0);
    pen.fill_rounded((left - 2.0, top - 2.0, w + 4.0, h + 4.0), 3.0, &paint(pen.canvas, INK)?);
    pen.fill_rect((left, top, w, h), &paint(pen.canvas, Color::hex(0xffffff, 1.0))?);
    let at = pen.point(left, top);
    let to = rect(at.0, at.1, w * pen.k, h * pen.k);
    pen.canvas
        .image(bitmap, &to, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC);
    Ok(())
}

/// The things out of a picture where they were in it. Those that go are faint, and the one below the pointer is on its
/// way to change.
fn draw_things(pen: &Pen, shots: &[ID2D1Bitmap1], keep: u32, hot: Option<Hit>, area: &Rect) -> Result<()> {
    let (x, y, w, h) = (area.x as f32, area.y as f32, area.width as f32, area.height as f32);
    pen.fill_rounded((x, y, w, h), 4.0, &paint(pen.canvas, INK)?);
    pen.fill_rounded(
        (x + 1.5, y + 1.5, w - 3.0, h - 3.0),
        2.5,
        &paint(pen.canvas, Color::hex(0xffffff, 1.0))?,
    );
    for (i, bitmap) in shots.iter().enumerate() {
        // SAFETY: only asks for its size.
        let size = unsafe { bitmap.GetPixelSize() };
        let size = (f64::from(size.width.max(1)), f64::from(size.height.max(1)));
        let place = layout::fitted(area, size);
        let at = pen.point(place.x as f32, place.y as f32);
        let to = rect(at.0, at.1, place.width as f32 * pen.k, place.height as f32 * pen.k);
        let part = match (keep >> i & 1 == 1, hot == Some(Hit::Thing(i))) {
            (true, false) => 1.0,
            (true, true) => 0.75,
            (false, true) => 0.4,
            (false, false) => 0.16,
        };
        let mode = D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC;
        pen.canvas.faded_image(bitmap, &to, mode, part);
    }
    Ok(())
}

/// The pictures side by side, those that go in the background, and two ends to take hold of.
fn draw_film(pen: &Pen, shots: &[ID2D1Bitmap1], (from, to): (f32, f32), area: &Rect) -> Result<()> {
    let canvas = pen.canvas;
    let (x, y, w, h) = (area.x as f32, area.y as f32, area.width as f32, area.height as f32);
    let cell = w / shots.len().max(1) as f32;
    for (i, bitmap) in shots.iter().enumerate() {
        // SAFETY: only asks for its size.
        let size = unsafe { bitmap.GetPixelSize() };
        let (bw, bh) = (size.width.max(1) as f32, size.height.max(1) as f32);
        // Fills its place; what sticks out is cut off.
        let zoom = (cell / bw).max(h / bh);
        let (iw, ih) = (bw * zoom, bh * zoom);
        let (left, k) = (x + i as f32 * cell, pen.k);
        let corner = pen.point(left, y);
        canvas.push_clip(corner.0, corner.1, cell * k, h * k);
        let at = pen.point(left + (cell - iw) / 2.0, y + (h - ih) / 2.0);
        let to = rect(at.0, at.1, iw * k, ih * k);
        canvas.image(bitmap, &to, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC);
        canvas.pop_clip();
    }
    let away = paint(canvas, Color { a: 0.72, ..PAPER })?;
    pen.fill_rect((x, y, w * from, h), &away);
    pen.fill_rect((x + w * to, y, w * (1.0 - to), h), &away);
    let (busy, light) = (paint(canvas, BUSY)?, paint(canvas, PAPER)?);
    let (left, right) = (x + w * from, x + w * to);
    for top in [y - 2.0, y + h - 0.5] {
        pen.fill_rect((left, top, right - left, 2.5), &busy);
    }
    for middle in [left - 3.0, right + 3.0] {
        pen.fill_rounded((middle - 5.0, y - 4.0, 10.0, h + 8.0), 4.0, &busy);
        pen.fill_rounded((middle - 1.0, y + h / 2.0 - 7.0, 2.0, 14.0), 1.0, &light);
    }
    Ok(())
}

/// A line with a handle, and below it the sizes along it as far as there is room for them.
fn draw_scale(pen: &Pen, size: &Size, marks: &[Line], line: &Rect) -> Result<()> {
    let (x, y, w, at) = (line.x as f32, line.y as f32, line.width as f32, size.at as f32);
    let (busy, light) = (paint(pen.canvas, BUSY)?, paint(pen.canvas, PAPER)?);
    let (soft, rest) = (pen.canvas.brush(SOFT)?, paint(pen.canvas, LINE)?);
    pen.fill_rounded((x, y - 2.5, w, 5.0), 2.5, &rest);
    pen.fill_rounded((x, y - 2.5, (w * at).max(5.0), 5.0), 2.5, &busy);
    // The ends come first, the others where they leave them room.
    let last = marks.len().saturating_sub(1);
    let order = [0, last].into_iter().chain(1..last);
    let mut taken: Vec<(f32, f32)> = Vec::new();
    for i in order {
        let (Some((place, _)), Some((text, width, _))) = (size.marks.get(i), marks.get(i)) else {
            continue;
        };
        let (middle, half) = (x + w * *place as f32, width / pen.k / 2.0);
        let left = (middle - half).clamp(x - 6.0, x + w + 6.0 - 2.0 * half);
        if taken
            .iter()
            .any(|(from, to)| left < to + 7.0 && left + 2.0 * half > from - 7.0)
        {
            continue;
        }
        taken.push((left, left + 2.0 * half));
        pen.fill_rect((middle - 0.75, y + 4.5, 1.5, 4.0), &rest);
        pen.text(text, left, y + 10.0, &soft);
    }
    let knob = x + w * at;
    pen.fill_rounded((knob - 8.0, y - 8.0, 16.0, 16.0), 8.0, &busy);
    pen.fill_rounded((knob - 3.0, y - 3.0, 6.0, 6.0), 3.0, &light);
    Ok(())
}
