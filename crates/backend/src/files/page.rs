//! A picture with words on it: its lines, as Windows or `lines` found them, and the piece of it that `letters` reads.

use super::Outcome;
use super::letters::{Letters, may_miss_hats};
use super::lines::Place;
use super::plane::{Part, Plane};
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapFrame, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
    ExifOrientationMode, SoftwareBitmap,
};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{Buffer, DataReader, DataWriter};

/// Room around a line of Windows, as a part of its height: accents stand high above the letters. Above, below and at both
/// ends.
const ROOM: (f64, f64, f64) = (0.25, 0.1, 0.1);
/// Room below a line without any of these letters, which reach below the others: it ends right under them, through the
/// dots that Windows does not know.
const DOTS: f64 = 0.3;
const DEEP: [char; 9] = ['g', 'j', 'p', 'q', 'y', 'Q', '(', '[', '{'];
/// The other lines have all of their room, or a little less. In capitals, which stand close on signs, the gaps between
/// words show better when they are made this much wider.
const ALL: (f64, f64, f64) = (0.075, 0.075, 0.0);
const WIDER: f64 = 1.25;
/// Many fonts press the hat of "Ầ" flat onto the letter, where it gets lost under the other accent. It shows when that one
/// is cut off, this much of the line, and when all that stands above the letters is made this many times as high. Each
/// alone also takes other accents for hats, but hardly ever the same ones.
const CUT: [f64; 2] = [0.05, 0.1];
const TALLER: f64 = 2.5;
/// A picture tilted by less than this many degrees is read as it is.
const TILT: f64 = 0.3;
/// Lines whose letters are less sure than this may be read wrong: those on signs. On paper they are surer.
const SURE: f32 = 0.8;
/// Windows reads letters of at least this height (pixels).
const HEIGHT: usize = 64;
/// What the edge of a sign beside its words is read as.
const EDGE: &str = "\"'“”‘’_.,;:^~`|";
/// What the model writes between two digits it takes for a fraction, hardly ever right on a sign.
const FRACTION: char = '\u{2044}';
/// How close a dot stands before its line, in heights of the line.
const BESIDE: f64 = 2.0;

/// A line as Windows read it, or without a text when only `lines` found it. Its place is told on the picture once that is upright: from left to right and from top to
/// bottom.
pub(super) struct Line {
    pub text: String,
    pub x: (f64, f64),
    pub y: (f64, f64),
    /// How far the picture is tilted (degrees). Windows finds another angle in each size.
    pub tilt: f64,
    /// A dot or a dash before it, with a space.
    pub mark: String,
}

/// What `letters` reads on a line.
pub(super) struct Reading {
    pub words: String,
    /// How sure the letters are, and which part of them are words of the language, from 0 to 1.
    pub sure: f32,
    pub known: f32,
}

impl Reading {
    /// Without the gaps.
    pub fn letters(&self) -> usize {
        self.words.chars().filter(|c| !c.is_whitespace()).count()
    }

    /// Longer and better readings are worth more.
    pub fn worth(&self) -> f32 {
        (self.sure + self.known) * self.letters() as f32
    }
}

/// `(x, y)` around the middle of the picture once that is turned by `angle` (degrees).
fn turn((x, y): (f64, f64), angle: f64) -> (f64, f64) {
    let (sin, cos) = angle.to_radians().sin_cos();
    (x * cos - y * sin, x * sin + y * cos)
}

impl Line {
    /// One that `lines` found on a picture of which this is the middle.
    pub fn found(place: Place, middle: (f64, f64)) -> Self {
        let (x, y) = turn((place.middle.0 - middle.0, place.middle.1 - middle.1), -place.tilt);
        let half = (place.size.0 / 2.0, place.size.1 / 2.0);
        Self {
            text: String::new(),
            x: (middle.0 + x - half.0, middle.0 + x + half.0),
            y: (middle.1 + y - half.1, middle.1 + y + half.1),
            tilt: place.tilt,
            mark: String::new(),
        }
    }

    /// Windows tells the dots of a list as lines of their own: how far after this `dot` the line begins, if it belongs to
    /// it.
    pub fn after(&self, dot: &Self) -> Option<f64> {
        let middle = f64::midpoint(dot.y.0, dot.y.1);
        let gap = self.x.0 - dot.x.1;
        let close = (self.y.0..self.y.1).contains(&middle) && (0.0..BESIDE * (self.y.1 - self.y.0)).contains(&gap);
        close.then_some(gap)
    }

    fn is_beside(&self, other: &Self) -> bool {
        self.x.0 < other.x.1 && other.x.0 < self.x.1
    }

    /// Where it goes among `lines`: before the first one below it. Columns stay together.
    pub fn place_among<'a>(&self, mut lines: impl Iterator<Item = &'a Self>, middle: (f64, f64)) -> Option<usize> {
        lines.position(|line| {
            let line = line.tilted(self.tilt, middle);
            line.y.0 > self.y.0 && line.is_beside(self)
        })
    }

    /// Both are the same line, found twice.
    pub fn is(&self, other: &Self, middle: (f64, f64)) -> bool {
        let other = other.tilted(self.tilt, middle);
        let shared = self.y.1.min(other.y.1) - self.y.0.max(other.y.0);
        shared > 0.4 * (self.y.1 - self.y.0).min(other.y.1 - other.y.0) && self.is_beside(&other)
    }

    /// Where it would be if the picture, whose middle is given, were tilted by `tilt`.
    pub fn tilted(&self, tilt: f64, middle: (f64, f64)) -> Self {
        let center = (f64::midpoint(self.x.0, self.x.1), f64::midpoint(self.y.0, self.y.1));
        let (x, y) = turn((center.0 - middle.0, center.1 - middle.1), self.tilt - tilt);
        let (dx, dy) = (x + middle.0 - center.0, y + middle.1 - center.1);
        Self {
            text: self.text.clone(),
            mark: self.mark.clone(),
            x: (self.x.0 + dx, self.x.1 + dx),
            y: (self.y.0 + dy, self.y.1 + dy),
            tilt,
        }
    }
}

/// A picture as it is meant to be seen, for Windows and as pixels (BGRA).
pub(super) fn open(picture: &BitmapFrame, scale: f64) -> Outcome<(SoftwareBitmap, Vec<u8>)> {
    // As the picture lies in the file: turned photos have both sides the other way around.
    let scaled = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(scaled(picture.PixelWidth()?))?;
    transform.SetScaledHeight(scaled(picture.PixelHeight()?))?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let mut seen = picture
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?;
    let bytes = seen.PixelWidth()? as u32 * seen.PixelHeight()? as u32 * 4;
    let mut bgra = vec![0; bytes as usize];
    {
        // A large picture is not kept once more than it has to be.
        let buffer = Buffer::Create(bytes)?;
        seen.CopyToBuffer(&buffer)?;
        DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bgra)?;
    }
    if on_paper(&mut bgra) {
        seen = bitmap(&bgra, seen.PixelWidth()? as usize)?;
    }
    Ok((seen, bgra))
}

fn bitmap(bgra: &[u8], width: usize) -> Outcome<SoftwareBitmap> {
    let height = bgra.len() / 4 / width;
    let writer = DataWriter::new()?;
    writer.WriteBytes(bgra)?;
    let format = BitmapPixelFormat::Bgra8;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, format, width as i32, height as i32);
    Ok(bitmap?)
}

/// How light a picture is.
pub(super) struct Page {
    light: Vec<u8>,
    width: usize,
    height: usize,
}

impl Page {
    pub fn new(bgra: &[u8], width: usize) -> Self {
        let light = |px: &[u8; 4]| {
            let [b, g, r, _] = px.map(u32::from);
            ((b * 29 + g * 150 + r * 77) >> 8) as u8
        };
        Self {
            light: bgra.as_chunks::<4>().0.iter().map(light).collect(),
            width,
            height: bgra.len() / 4 / width,
        }
    }

    pub fn middle(&self) -> (f64, f64) {
        ((self.width as f64 - 1.0) / 2.0, (self.height as f64 - 1.0) / 2.0)
    }

    /// What `letters` reads on `line`.
    pub fn read(&self, line: &Line, letters: &Letters) -> Outcome<Reading> {
        let mut reading = self.look(line, letters)?;
        // The places of the other lines are not close enough for this.
        if line.text.is_empty() || !may_miss_hats(&reading.words) {
            return Ok(reading);
        }
        let again = |part: &Plane| -> Outcome<Vec<String>> {
            Ok(letters.with_hats(&reading.words, &letters.read(part, 1.0)?.0))
        };
        let (above, _, beside) = ROOM;
        let mut cut = Vec::new();
        for part in CUT {
            cut.push(again(&self.part(line, (-part, DOTS, beside)))?);
        }
        if cut.iter().all(|words| words.join(" ") == reading.words) {
            return Ok(reading);
        }
        if let Some(taller) = with_taller_accents(&self.part(line, (above, DOTS, beside))) {
            let taller = again(&taller)?;
            let words = reading.words.split(' ').enumerate();
            let words = words.map(|(at, word)| {
                let both = cut.iter().any(|cut| cut[at] == taller[at]);
                if both { &taller[at][..] } else { word }
            });
            reading.words = words.collect::<Vec<_>>().join(" ");
        }
        Ok(reading)
    }

    /// When it is not sure of what it sees, it looks twice.
    fn look(&self, line: &Line, letters: &Letters) -> Outcome<Reading> {
        let read = |room, wider| -> Outcome<Reading> {
            let (words, sure) = letters.read(&self.part(line, room), wider)?;
            let known = words.split(' ').filter(|word| letters.knows(word));
            let known = known.map(str::len).sum::<usize>() as f32 / words.len().max(1) as f32;
            Ok(Reading { words, sure, known })
        };
        let better = |a: Reading, b: Reading| if b.sure + b.known > a.sure + a.known { b } else { a };
        if !line.text.is_empty() {
            let (above, below, beside) = ROOM;
            let below = if line.text.contains(DEEP) { below } else { DOTS };
            let room = (above, below, beside);
            let first = read(room, 1.0)?;
            return Ok(if first.sure < SURE {
                better(first, read(room, WIDER)?)
            } else {
                first
            });
        }
        let mut reading = better(read(ALL, 1.0)?, read((0.0, 0.0, 0.0), WIDER)?);
        // The edge of the sign beside it.
        let words = reading
            .words
            .trim_matches(|c: char| c.is_whitespace() || EDGE.contains(c));
        reading.words = words.replace(FRACTION, "");
        Ok(reading)
    }

    /// What Windows reads on `line` when it gets to see nothing else.
    pub fn alone(&self, line: &Line, engine: &OcrEngine) -> Outcome<String> {
        let part = self.part(line, ROOM);
        let larger = HEIGHT.div_ceil(part.height).max(1);
        let (width, height) = (part.width * larger, part.height * larger);
        if width.max(height) > OcrEngine::MaxImageDimension()? as usize {
            return Ok(String::new());
        }
        let part = part.resized(part.whole(), width, height);
        let bgra: Vec<u8> = (part.values.iter())
            .flat_map(|v| [*v as u8, *v as u8, *v as u8, 255])
            .collect();
        let found = engine.RecognizeAsync(&bitmap(&bgra, width)?)?.join()?;
        Ok(found.Text()?.to_string_lossy())
    }

    /// `line` upright, with this much room around it.
    fn part(&self, line: &Line, (above, below, beside): (f64, f64, f64)) -> Plane {
        let (wide, high) = (line.x.1 - line.x.0, line.y.1 - line.y.0);
        let (width, height) = (wide + 2.0 * beside * high, high * (1.0 + above + below));
        let (left, top) = (line.x.0 - beside * high, line.y.0 - above * high);
        let (tilt, middle) = (line.tilt, self.middle());
        let (width, height) = (width.max(1.0) as usize, height.max(1.0) as usize);
        let mut values = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let (dx, dy) = turn((left + x as f64 - middle.0, top + y as f64 - middle.1), tilt);
                values.push(self.at(middle.0 + dx, middle.1 + dy));
            }
        }
        Plane::new(width, height, values)
    }

    /// How light it is between four places. Beyond its edges it goes on as it ends.
    fn at(&self, x: f64, y: f64) -> f32 {
        let (x, y) = (
            x.clamp(0.0, self.width as f64 - 1.0),
            y.clamp(0.0, self.height as f64 - 1.0),
        );
        let (left, top) = (x as usize, y as usize);
        let (fx, fy) = ((x - left as f64) as f32, (y - top as f64) as f32);
        let light =
            |x: usize, y: usize| f32::from(self.light[y.min(self.height - 1) * self.width + x.min(self.width - 1)]);
        let blend = |a: f32, b: f32, f: f32| a + (b - a) * f;
        blend(
            blend(light(left, top), light(left + 1, top), fx),
            blend(light(left, top + 1), light(left + 1, top + 1), fx),
            fy,
        )
    }
}

/// A line of capitals whose accents are `TALLER`. `None` when nothing stands above the letters.
fn with_taller_accents(line: &Plane) -> Option<Plane> {
    let mut sorted = line.values.clone();
    sorted.sort_by(f32::total_cmp);
    // There is more ground than ink.
    let ground = sorted[sorted.len() / 2];
    let ink = |row: &[f32]| row.iter().map(|v| (v - ground).abs()).sum::<f32>();
    let ink: Vec<f32> = line.values.chunks_exact(line.width).map(ink).collect();
    let most = ink.iter().copied().fold(0.0, f32::max);
    let top = ink.iter().position(|&row| row > most / 2.0)?;
    if top == 0 || top > line.height / 2 {
        return None;
    }
    let above = Part {
        x: (0, line.width),
        y: (0, top),
    };
    let height = (top as f64 * TALLER) as usize;
    let mut values = line.resized(above, line.width, height).values;
    values.extend(&line.values[top * line.width..]);
    Some(Plane::new(line.width, height + line.height - top, values))
}

/// The lines Windows finds on a picture this many times as large as the one their places are told on.
pub(super) fn lines(engine: &OcrEngine, picture: &SoftwareBitmap, size: f64) -> Outcome<Vec<Line>> {
    let found = engine.RecognizeAsync(picture)?.join()?;
    let tilt = found.TextAngle().and_then(|angle| angle.Value()).unwrap_or(0.0);
    let tilt = if tilt.abs() < TILT { 0.0 } else { tilt };
    let mut lines = Vec::new();
    for line in found.Lines()? {
        let (mut x, mut y) = ((f64::MAX, f64::MIN), (f64::MAX, f64::MIN));
        for word in line.Words()? {
            let place = word.BoundingRect()?;
            let (left, top) = (f64::from(place.X) / size, f64::from(place.Y) / size);
            let (right, bottom) = (
                left + f64::from(place.Width) / size,
                top + f64::from(place.Height) / size,
            );
            x = (x.0.min(left), x.1.max(right));
            y = (y.0.min(top), y.1.max(bottom));
        }
        if x.0 < x.1 && y.0 < y.1 {
            lines.push(Line {
                text: line.Text()?.to_string_lossy(),
                x,
                y,
                tilt,
                mark: String::new(),
            });
        }
    }
    Ok(lines)
}

/// Words on a see-through picture would lie on black: puts them on white, or on black when they are light themselves.
/// `false` when it is not see-through.
fn on_paper(bgra: &mut [u8]) -> bool {
    let px = bgra.as_chunks_mut::<4>().0;
    let (mut covered, mut light) = (0u64, 0u64);
    for px in px.iter() {
        covered += u64::from(px[3]);
        light += px[..3].iter().map(|v| u64::from(*v)).sum::<u64>();
    }
    if covered == 255 * px.len() as u64 {
        return false;
    }
    let paper = light < covered * 3 / 2;
    for px in px.iter_mut() {
        if paper {
            let through = 255 - px[3];
            px[..3].iter_mut().for_each(|v| *v = v.saturating_add(through));
        }
        px[3] = 255;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_found_line_is_read_where_it_is() {
        let place = Place {
            middle: (120.0, 40.0),
            size: (80.0, 20.0),
            tilt: 12.0,
        };
        let middle = (200.0, 150.0);
        let line = Line::found(place, middle);
        let center = (f64::midpoint(line.x.0, line.x.1), f64::midpoint(line.y.0, line.y.1));
        let back = turn((center.0 - middle.0, center.1 - middle.1), line.tilt);
        assert!((back.0 + middle.0 - 120.0).abs() < 1e-9 && (back.1 + middle.1 - 40.0).abs() < 1e-9);
        assert!((line.x.1 - line.x.0 - 80.0).abs() < 1e-9 && (line.y.1 - line.y.0 - 20.0).abs() < 1e-9);
    }

    #[test]
    fn accents_get_taller_and_letters_stay() {
        // An accent two high, a gap, and a letter six high on a line twelve high.
        let row = |ink: usize| (0..10).map(move |x| if x < ink { 0.0 } else { 200.0 });
        let rows = [0, 2, 2, 0, 4, 4, 4, 4, 4, 4, 0, 0];
        let line = Plane::new(10, 12, rows.into_iter().flat_map(row).collect());
        let taller = with_taller_accents(&line).unwrap();
        assert_eq!((taller.width, taller.height), (10, 18));
        assert_eq!(taller.values[100..], line.values[40..]);
        let dark = (0..10).filter(|y| taller.values[y * 10] < 100.0).count();
        assert!((4..=5).contains(&dark), "{dark} from two");
        assert_eq!(
            with_taller_accents(&Plane::new(10, 8, line.values[40..].to_vec())),
            None
        );
    }

    #[test]
    fn a_line_found_twice_is_one() {
        let line = |x: (f64, f64), y: (f64, f64)| Line {
            text: String::new(),
            x,
            y,
            tilt: 0.0,
            mark: String::new(),
        };
        let middle = (400.0, 300.0);
        let first = line((10.0, 300.0), (20.0, 44.0));
        assert!(first.is(&line((14.0, 280.0), (24.0, 47.0)), middle));
        assert!(!first.is(&line((10.0, 300.0), (41.0, 65.0)), middle), "the next one");
        assert!(
            !first.is(&line((340.0, 600.0), (20.0, 44.0)), middle),
            "in another column"
        );
        // Windows sees the same line at another angle in another size.
        let other = first.tilted(9.0, middle);
        assert!(other.y.0 > 60.0 && first.is(&other, middle));
    }

    #[test]
    fn dark_words_on_nothing_get_paper() {
        let mut dark = [0, 0, 0, 255, 0, 0, 0, 0];
        assert!(on_paper(&mut dark));
        assert_eq!(dark, [0, 0, 0, 255, 255, 255, 255, 255]);
        let mut light = [240, 240, 240, 255, 0, 0, 0, 0];
        assert!(on_paper(&mut light));
        assert_eq!(light, [240, 240, 240, 255, 0, 0, 0, 255]);
        assert!(!on_paper(&mut [1, 2, 3, 255]));
    }
}
