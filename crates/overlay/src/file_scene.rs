//! What shows of files held over a pet or given to it: the boxes to let them go in (`boxes`), the sheet of paper with
//! everything else (`sheet`), and the card with the work in the taskbar (`card`). All of it is made when files come and
//! goes with them, so it costs nothing the rest of the time.

mod boxes;
mod card;
mod icons;
mod layout;
mod sheet;

pub use boxes::Boxes;
pub use card::{Card, Shelf, Sign, Spot};
pub use layout::{
    CARD, REACH, Row, along, card_on_ground, grown, inside, line_width, on_cross, secret_line, sheet as sheet_at,
};
pub use sheet::{Body, Choice, Sheet, Size};

use crate::gfx::{Canvas, Color, Gfx, Group, Layer, rect};
use crate::sim::{Point, Rect};
use anyhow::Result;
use boxes::BoxLayer;
use card::CardLayer;
use sheet::SheetLayer;
use tinyworld_backend::files::{Job, Kind};
use windows::Win32::Graphics::Direct2D::{
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_ROUNDED_RECT, ID2D1Bitmap1, ID2D1Brush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    IDWriteTextFormat, IDWriteTextLayout,
};

const INK: Color = Color::hex(0x2a2340, 1.0);
const FAINT: Color = Color::hex(0x2a2340, 0.4);
const SOFT: Color = Color::hex(0x6b6285, 1.0);
const PAPER: Color = Color::hex(0xfffaf0, 1.0);
const HOT: Color = Color::hex(0xffe08a, 1.0);
const LINE: Color = Color::hex(0xe5dccb, 1.0);
const BUSY: Color = Color::hex(0x8a6cf0, 1.0);

/// How far beside a thing in a picture the pointer still takes it (CSS pixels), and how much of it has to show there.
const TOUCH: f64 = 10.0;
const SHOWS: u8 = 60;

/// `picture` after `turns` quarter turns to the right.
pub fn turned((width, height, bgra): &(u32, u32, Vec<u8>), turns: u32) -> (u32, u32, Vec<u8>) {
    let (w, h) = (*width as usize, *height as usize);
    let (across, down) = if turns % 2 == 1 { (h, w) } else { (w, h) };
    let px = bgra.as_chunks::<4>().0;
    let mut to = Vec::with_capacity(bgra.len());
    for y in 0..down {
        for x in 0..across {
            let (from_x, from_y) = match turns % 4 {
                0 => (x, y),
                1 => (y, h - 1 - x),
                2 => (w - 1 - x, h - 1 - y),
                _ => (w - 1 - y, x),
            };
            to.extend(px[from_y * w + from_x]);
        }
    }
    (across as u32, down as u32, to)
}

/// Pixels along the longer side of the small picture of the first file.
pub fn picture_side(px: f64) -> u32 {
    (44.0 * px).ceil() as u32
}

/// Something a pet can do with files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Do(Job),
    /// All there is, on the sheet.
    More,
}

/// The same with its words.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub slot: Slot,
    pub label: String,
    /// A few words at the end of its line on the sheet.
    pub note: String,
    /// Would change nothing.
    pub idle: bool,
}

/// What is below the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// A line, a button, the film or the scale, and the rest of the sheet.
    Row(usize),
    Go,
    Leave,
    Slide,
    /// Turn the picture to the left, or to the right.
    Turn(bool),
    /// One of the things that stand out of a picture.
    Thing(usize),
    /// Shows the letters of a password, or hides them.
    Eye,
    Paper,
    /// The card with the work, and the cross at its end.
    Card,
    Cross,
}

/// Pixels, and their copy on the graphics device.
struct Picture {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
    bitmap: Option<ID2D1Bitmap1>,
}

impl Picture {
    fn new((width, height, bgra): (u32, u32, Vec<u8>)) -> Self {
        Self {
            width,
            height,
            bgra,
            bitmap: None,
        }
    }

    fn bitmap(&mut self, gfx: &Gfx) -> Result<ID2D1Bitmap1> {
        if let Some(bitmap) = &self.bitmap {
            return Ok(bitmap.clone());
        }
        let bitmap = gfx.bitmap(self.width, self.height, &self.bgra)?;
        self.bitmap = Some(bitmap.clone());
        Ok(bitmap)
    }
}

/// All there is to show at once.
pub struct Shown<'a> {
    pub boxes: Option<Boxes<'a>>,
    pub sheet: Option<(Sheet, Rect)>,
    pub card: Option<(Card, Spot)>,
    pub hot: Option<Hit>,
}

pub struct FileScene {
    group: Group,
    boxes: BoxLayer,
    sheet: SheetLayer,
    card: CardLayer,
    picture: Option<Picture>,
    /// Along a video, the same picture turned to every side, or each thing in a picture alone.
    film: Vec<Picture>,
}

impl FileScene {
    pub fn new(gfx: &Gfx) -> Result<Self> {
        let (group, [boxes, sheet, card]) = layers(gfx)?;
        Ok(Self {
            group,
            boxes: BoxLayer::new(boxes),
            sheet: SheetLayer::new(sheet),
            card: CardLayer::new(card),
            picture: None,
            film: Vec::new(),
        })
    }

    /// Before the graphics device is made again.
    pub fn release(&mut self) {
        self.card.release();
    }

    /// The same on a new graphics device. The old layers went with the old one.
    pub fn rebuild(self, gfx: &Gfx) -> Result<Self> {
        let (group, [boxes, sheet, card]) = layers(gfx)?;
        let (mut picture, mut film) = (self.picture, self.film);
        for picture in picture.iter_mut().chain(&mut film) {
            picture.bitmap = None;
        }
        Ok(Self {
            group,
            boxes: BoxLayer::new(boxes),
            sheet: SheetLayer::new(sheet),
            card: self.card.rebuilt(card),
            picture,
            film,
        })
    }

    pub fn destroy(&self, gfx: &Gfx) {
        gfx.remove(&self.group);
    }

    /// The picture of the first file, BGRA with premultiplied alpha.
    pub fn set_picture(&mut self, picture: Option<(u32, u32, Vec<u8>)>) {
        self.picture = picture.map(Picture::new);
        self.sheet.forget();
        self.card.forget();
    }

    pub fn set_film(&mut self, film: impl Iterator<Item = (u32, u32, Vec<u8>)>) {
        self.film = film.map(Picture::new).collect();
        self.sheet.forget();
    }

    /// The thing in the picture on a sheet at `area` that is at `point`, or closest to it.
    pub fn thing_at(&self, area: &Rect, point: Point) -> Option<usize> {
        let size = self.film.first().map(|picture| (picture.width, picture.height))?;
        let place = layout::fitted(&layout::things(area), (f64::from(size.0), f64::from(size.1)));
        let zoom = f64::from(size.0) / place.width;
        let at = ((point.x - place.x) * zoom, (point.y - place.y) * zoom);
        let pictures = self.film.iter().map(|picture| &picture.bgra[..]);
        closest(pictures, size.0 as usize, at, TOUCH * zoom)
    }

    /// The sheet is on its way up or down.
    pub fn moves(&self) -> bool {
        self.sheet.moves()
    }

    pub fn place(&mut self, gfx: &Gfx, shown: Shown, px: f64) -> Result<()> {
        self.boxes.place(gfx, shown.boxes.as_ref(), px)?;
        let hot = shown.hot;
        let on_sheet = shown.sheet.map(|(sheet, area)| (sheet, area, hot));
        self.sheet
            .place(gfx, on_sheet, self.picture.as_mut(), &mut self.film, px)?;
        let on_card = hot.filter(|hit| matches!(hit, Hit::Card | Hit::Cross));
        let card = shown.card.as_ref().map(|(card, spot)| (card, *spot, on_card));
        self.card.place(gfx, card, self.picture.as_mut(), px)
    }
}

/// Which of these pictures, all of this width, shows something closest to `at`, at most `reach` away (pixels).
fn closest<'a>(pictures: impl Iterator<Item = &'a [u8]>, width: usize, at: (f64, f64), reach: f64) -> Option<usize> {
    // Asked whenever the pointer moves: only looks around it.
    let near = |at: f64, side: usize| {
        let (from, to) = ((at - reach).max(0.0) as usize, (at + reach).max(0.0).ceil() as usize);
        from.min(side)..to.min(side)
    };
    let away = |bgra: &[u8]| {
        let px = bgra.as_chunks::<4>().0;
        let rows = near(at.1, px.len() / width);
        let places = rows.flat_map(|y| near(at.0, width).map(move |x| (x, y)));
        let shows = places.filter(|(x, y)| px[y * width + x][3] > SHOWS);
        let away = shows.map(|(x, y)| (x as f64 + 0.5 - at.0).hypot(y as f64 + 0.5 - at.1));
        away.min_by(f64::total_cmp)
    };
    let all = pictures.enumerate().filter_map(|(i, bgra)| Some((i, away(bgra)?)));
    all.filter(|(_, away)| *away <= reach)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(i, _)| i)
}

/// Later ones lie above the earlier: a box sinks behind the sheet that came out of it.
fn layers(gfx: &Gfx) -> Result<(Group, [Layer; 3])> {
    let group = gfx.group()?;
    let layer = || -> Result<Layer> {
        let mut layer = gfx.layer(Some(&group))?;
        layer.set_visible(false)?;
        Ok(layer)
    };
    let layers = [layer()?, layer()?, layer()?];
    Ok((group, layers))
}

/// Draws in CSS pixels from a corner.
struct Pen<'a> {
    canvas: &'a Canvas,
    k: f32,
    at: (f32, f32),
}

/// Left, top, width and height.
type Area = (f32, f32, f32, f32);

impl Pen<'_> {
    /// In pixels of the canvas.
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        ((x + self.at.0) * self.k, (y + self.at.1) * self.k)
    }

    fn fill_rect(&self, (x, y, w, h): Area, brush: &ID2D1Brush) {
        let (x, y) = self.point(x, y);
        self.canvas.fill_rect(x, y, w * self.k, h * self.k, brush);
    }

    fn fill_rounded(&self, (x, y, w, h): Area, radius: f32, brush: &ID2D1Brush) {
        let (x, y) = self.point(x, y);
        let shape = D2D1_ROUNDED_RECT {
            rect: rect(x, y, w * self.k, h * self.k),
            radiusX: radius * self.k,
            radiusY: radius * self.k,
        };
        self.canvas.fill_rounded(&shape, brush);
    }

    fn text(&self, text: &IDWriteTextLayout, x: f32, y: f32, brush: &ID2D1Brush) {
        let (x, y) = self.point(x, y);
        self.canvas.text(text, x, y, brush);
    }

    fn svg(&self, icon: &str, x: f32, y: f32, size: f32) -> Result<()> {
        let (x, y) = self.point(x, y);
        self.canvas.svg(icon, x, y, size * self.k)
    }
}

fn paint(canvas: &Canvas, color: Color) -> Result<ID2D1Brush> {
    Ok(canvas.brush(color)?.into())
}

/// The small picture of the files in a square with a white frame, or the icon of their kind.
fn tile(pen: &Pen, bitmap: Option<&ID2D1Bitmap1>, kind: Kind, (x, y, side): (f32, f32, f32)) -> Result<()> {
    pen.fill_rounded((x, y, side, side), 4.0, &paint(pen.canvas, INK)?);
    let white = paint(pen.canvas, Color::hex(0xffffff, 1.0))?;
    pen.fill_rounded((x + 1.5, y + 1.5, side - 3.0, side - 3.0), 2.5, &white);
    let Some(bitmap) = bitmap else {
        let icon = side * 0.62;
        return pen.svg(
            icons::kind(kind),
            x + (side - icon) / 2.0,
            y + (side - icon) / 2.0,
            icon,
        );
    };
    // SAFETY: only asks for its size.
    let size = unsafe { bitmap.GetPixelSize() };
    let (w, h) = (size.width.max(1) as f32, size.height.max(1) as f32);
    // Photos fill the square; the icons of Explorer for the other kinds are shown as a whole.
    let full = matches!(kind, Kind::Picture | Kind::Video);
    let inner = side - 5.0;
    let zoom = if full {
        (inner / w).max(inner / h)
    } else {
        (inner / w).min(inner / h)
    };
    let (iw, ih) = (w * zoom, h * zoom);
    let corner = pen.point(x + 2.5, y + 2.5);
    pen.canvas.push_clip(corner.0, corner.1, inner * pen.k, inner * pen.k);
    let at = pen.point(x + (side - iw) / 2.0, y + (side - ih) / 2.0);
    let to = rect(at.0, at.1, iw * pen.k, ih * pen.k);
    pen.canvas
        .image(bitmap, &to, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC);
    pen.canvas.pop_clip();
    Ok(())
}

/// `text` on one line, cut with "…" where it gets longer than `room` pixels, with its width and height.
fn one_line(gfx: &Gfx, text: &str, format: &IDWriteTextFormat, room: f32) -> Result<(IDWriteTextLayout, f32, f32)> {
    let (layout, ..) = gfx.layout(text, format, room.max(1.0))?;
    let trimming = DWRITE_TRIMMING {
        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
        ..Default::default()
    };
    let mut size = DWRITE_TEXT_METRICS::default();
    // SAFETY: `trimming` is copied, the layout keeps its own reference to the sign, and `size` has room for the answer.
    unsafe {
        layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        layout.SetTrimming(&trimming, &gfx.ellipsis(format)?)?;
        layout.GetMetrics(&mut size)?;
    }
    Ok((layout, size.width, size.height))
}

#[cfg(test)]
mod tests {
    use super::{closest, turned};

    #[test]
    fn the_pointer_takes_the_closest_thing() {
        // Two dots on a row of ten places.
        let dot = |at: usize| {
            (0..10)
                .flat_map(|x| [if x == at { 255 } else { 0 }; 4])
                .collect::<Vec<u8>>()
        };
        let (left, right) = (dot(1), dot(8));
        let at = |x: f64| closest([&left[..], &right[..]].into_iter(), 10, (x, 0.5), 2.0);
        assert_eq!([1.5, 3.4, 5.0, 8.0].map(at), [Some(0), Some(0), None, Some(1)]);
    }

    #[test]
    fn a_picture_turns_to_the_right() {
        let px = |values: &[u8]| values.iter().flat_map(|v| [*v; 4]).collect::<Vec<u8>>();
        // 1 2 3
        // 4 5 6
        let picture = (3, 2, px(&[1, 2, 3, 4, 5, 6]));
        assert_eq!(turned(&picture, 0), picture);
        assert_eq!(turned(&picture, 1), (2, 3, px(&[4, 1, 5, 2, 6, 3])));
        assert_eq!(turned(&picture, 2), (3, 2, px(&[6, 5, 4, 3, 2, 1])));
        assert_eq!(turned(&picture, 3), (2, 3, px(&[3, 6, 2, 5, 1, 4])));
        assert_eq!(turned(&turned(&picture, 1), 3), picture);
    }
}
