//! Text, lines and pictures on pages as wide as a phone, in a PDF that only opens with a password. Windows sets the text
//! (DirectWrite), so that every script it has letters for comes out right, and the PDF carries the letters it needs.

use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{Document, EncryptionState, EncryptionVersion, Object, ObjectId, Permissions, Stream, dictionary};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;
use subsetter::GlyphRemapper;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_METRICS, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_GLYPH_METRICS,
    DWRITE_GLYPH_OFFSET, DWRITE_GLYPH_RUN, DWRITE_GLYPH_RUN_DESCRIPTION, DWRITE_LINE_METRICS, DWRITE_MATRIX,
    DWRITE_MEASURING_MODE, DWRITE_STRIKETHROUGH, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_UNDERLINE,
    DWriteCreateFactory, IDWriteFactory, IDWriteFontFace, IDWriteInlineObject, IDWritePixelSnapping_Impl,
    IDWriteTextLayout, IDWriteTextRenderer, IDWriteTextRenderer_Impl,
};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::core::{BOOL, IUnknown, Ref, implement, w};

/// A page in points. A phone shows it as wide as its screen.
pub const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 760.0;
pub const MARGIN: f32 = 24.0;
/// Space around the words of a cell.
const CELL: f32 = 5.0;
/// The narrowest column.
const COLUMN: f32 = 44.0;
const LINES: Color = Color(0xd9d4e3);
const HEAD: Color = Color(0xf3f0f8);

/// Why there is no PDF. Never holds the text.
pub type Failure = Box<dyn std::error::Error + Send + Sync>;
type Outcome<T> = Result<T, Failure>;

/// `0xrrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub size: f32,
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub struck: bool,
    pub code: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Web(String),
    /// What was begun with this number (`Book::begin`).
    Part(usize),
}

#[derive(Debug, Clone, PartialEq)]
struct Piece {
    /// Where it ends, in UTF-16.
    end: u32,
    look: Look,
    target: Option<Target>,
}

/// Words with their looks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Text {
    words: Vec<u16>,
    pieces: Vec<Piece>,
}

impl Text {
    pub fn of(words: &str, look: Look) -> Self {
        let mut text = Self::default();
        text.add(words, look, None);
        text
    }

    pub fn add(&mut self, words: &str, look: Look, target: Option<Target>) {
        self.words.extend(words.encode_utf16());
        let end = self.words.len() as u32;
        match self.pieces.last_mut() {
            Some(last) if last.look == look && last.target == target => last.end = end,
            _ => self.pieces.push(Piece { end, look, target }),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

/// One line that was set. Its items count from its upper left corner.
#[derive(Debug, Clone)]
pub struct Line {
    height: f32,
    items: Vec<Item>,
}

#[derive(Debug, Clone)]
enum Item {
    Letters {
        font: usize,
        size: f32,
        color: Color,
        /// The number in the PDF, and where it stands.
        glyphs: Vec<(u16, f32, f32)>,
    },
    Bar {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        color: Color,
    },
    Link {
        x: f32,
        width: f32,
        target: Target,
    },
}

/// A picture as JPEG.
#[derive(Debug, Clone)]
pub struct Picture {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

struct Font {
    /// Which file it is, and which of the fonts in that file.
    key: (Vec<u8>, u32),
    face: IDWriteFontFace,
    mapper: GlyphRemapper,
    /// By the number in the PDF: how far it moves on (thousandths of the size), and what it says.
    glyphs: BTreeMap<u16, (f32, String)>,
}

#[derive(Default)]
struct Page {
    content: String,
    links: Vec<([f32; 4], Target)>,
}

pub struct Book {
    write: IDWriteFactory,
    fonts: Vec<Font>,
    pictures: Vec<Picture>,
    pages: Vec<Page>,
    /// How far down the last page is filled.
    y: f32,
    parts: Vec<(usize, f32)>,
    /// Lines beside the text (x), for as long as they are here.
    pub bars: Vec<(f32, Color)>,
}

impl Book {
    pub fn new() -> Outcome<Self> {
        // SAFETY: takes no pointers and gives back a counted object.
        let write = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(Self {
            write,
            fonts: Vec::new(),
            pictures: Vec::new(),
            pages: vec![Page::default()],
            y: MARGIN,
            parts: Vec::new(),
            bars: Vec::new(),
        })
    }

    /// Something that a link can lead to starts here. It gets the next number, from 0.
    pub fn begin(&mut self) {
        self.parts.push((self.pages.len() - 1, self.y));
    }

    pub fn new_page(&mut self) {
        self.pages.push(Page::default());
        self.y = MARGIN;
    }

    /// Goes on with the next page unless `height` is left on this one.
    pub fn keep(&mut self, height: f32) {
        if self.y + height > HEIGHT - MARGIN && self.y > MARGIN {
            self.new_page();
        }
    }

    pub fn gap(&mut self, height: f32) {
        if self.y > MARGIN {
            let height = height.min(HEIGHT - MARGIN - self.y).max(0.0);
            self.beside(height);
            self.y += height;
        }
    }

    /// `text` between `left` and the right margin. `mark` stands before the first line, `fill` behind all of them.
    pub fn text(&mut self, text: &Text, left: f32, mark: Option<(&Text, f32)>, fill: Option<Color>) -> Outcome<()> {
        let inside = if fill.is_some() { 8.0 } else { 0.0 };
        let width = WIDTH - MARGIN - left - 2.0 * inside;
        let lines = self.set(text, width)?;
        let mut mark = match mark {
            Some((mark, x)) => self.set(mark, WIDTH)?.into_iter().next().map(|line| (line, x)),
            None => None,
        };
        let last = lines.len().saturating_sub(1);
        for (index, line) in lines.iter().enumerate() {
            let above = if index == 0 { inside } else { 0.0 };
            let below = if index == last { inside } else { 0.0 };
            let height = above + line.height + below;
            self.keep(height);
            self.beside(height);
            if let Some(color) = fill {
                self.fill(left, self.y, WIDTH - MARGIN - left, height, color);
            }
            if let Some((mark, x)) = mark.take() {
                self.put(&mark, x, self.y + above);
            }
            self.put(line, left + inside, self.y + above);
            self.y += height;
        }
        Ok(())
    }

    /// A line across the page.
    pub fn rule(&mut self, left: f32) {
        self.keep(1.0);
        self.fill(left, self.y, WIDTH - MARGIN - left, 0.8, LINES);
        self.y += 1.0;
    }

    /// As large as it is, or as the room between `left` and the right margin.
    pub fn picture(&mut self, picture: Picture, left: f32) {
        // Most of them are taken from a screen, where a pixel is less than a point.
        let (width, height) = (picture.width.max(1) as f32 * 0.6, picture.height.max(1) as f32 * 0.6);
        let scale = ((WIDTH - MARGIN - left) / width)
            .min((HEIGHT - 2.0 * MARGIN) / height)
            .min(1.0);
        let (width, height) = (width * scale, height * scale);
        self.keep(height);
        self.beside(height);
        let (y, number) = (HEIGHT - self.y - height, self.pictures.len());
        let page = self.pages.last_mut().expect("there is always a page");
        let _ = writeln!(
            page.content,
            "q {width:.2} 0 0 {height:.2} {left:.2} {y:.2} cm /P{number} Do Q"
        );
        self.pictures.push(picture);
        self.y += height;
    }

    /// The first row is the head.
    pub fn table(&mut self, rows: &[Vec<Text>], left: f32) -> Outcome<()> {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return Ok(());
        }
        let room = WIDTH - MARGIN - left;
        let mut widths = vec![0.0_f32; columns];
        for row in rows {
            for (width, cell) in widths.iter_mut().zip(row) {
                *width = width.max(self.width(cell)? + 2.0 * CELL + 1.0);
            }
        }
        share(&mut widths, room);
        for (index, row) in rows.iter().enumerate() {
            let mut cells = Vec::new();
            for (cell, width) in row.iter().zip(&widths) {
                cells.push(self.set(cell, width - 2.0 * CELL)?);
            }
            let height = |lines: &Vec<Line>| lines.iter().map(|line| line.height).sum::<f32>();
            // A row that no page has the room for loses its end.
            let tallest = cells.iter().map(height).fold(0.0, f32::max);
            let height = (tallest + 2.0 * CELL).min(HEIGHT - 2.0 * MARGIN);
            self.keep(height);
            self.beside(height);
            let whole: f32 = widths.iter().sum();
            if index == 0 {
                self.fill(left, self.y, whole, height, HEAD);
            }
            let mut x = left;
            for (cell, width) in cells.iter().zip(&widths) {
                let mut y = self.y + CELL;
                for line in cell {
                    if y + line.height > self.y + height {
                        break;
                    }
                    self.put(line, x + CELL, y);
                    y += line.height;
                }
                x += width;
            }
            for y in [self.y, self.y + height] {
                self.fill(left, y - 0.4, whole, 0.8, LINES);
            }
            let mut x = left;
            for width in std::iter::once(&0.0).chain(&widths) {
                x += width;
                self.fill(x - 0.4, self.y, 0.8, height, LINES);
            }
            self.y += height;
        }
        Ok(())
    }

    /// The bars beside something `height` high that comes next.
    fn beside(&mut self, height: f32) {
        for (x, color) in self.bars.clone() {
            self.fill(x, self.y, 2.0, height, color);
        }
    }

    fn fill(&mut self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        let page = self.pages.last_mut().expect("there is always a page");
        let y = HEIGHT - y - height;
        let _ = writeln!(
            page.content,
            "{} rg {x:.2} {y:.2} {width:.2} {height:.2} re f",
            told(color)
        );
    }

    fn put(&mut self, line: &Line, left: f32, top: f32) {
        for item in &line.items {
            match item {
                Item::Letters {
                    font,
                    size,
                    color,
                    glyphs,
                } => {
                    let shown = show(&self.fonts[*font], *size, glyphs, left, HEIGHT - top);
                    let page = self.pages.last_mut().expect("there is always a page");
                    let _ = writeln!(page.content, "BT {} rg /F{font} {size:.2} Tf{shown} ET", told(*color));
                }
                Item::Bar {
                    x,
                    y,
                    width,
                    height,
                    color,
                } => self.fill(left + x, top + y, *width, *height, *color),
                Item::Link { x, width, target } => {
                    let page = self.pages.last_mut().expect("there is always a page");
                    let (x, y) = (left + x, HEIGHT - top - line.height);
                    page.links.push(([x, y, x + width, y + line.height], target.clone()));
                }
            }
        }
    }

    fn layout(&self, text: &Text, width: f32) -> Outcome<IDWriteTextLayout> {
        let first = text.pieces.first().map_or(13.0, |piece| piece.look.size);
        // SAFETY: the text outlives the call that copies it, the names are constants, and every object is counted.
        unsafe {
            let format = self.write.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                first,
                w!("vi-vn"),
            )?;
            let layout = self
                .write
                .CreateTextLayout(&text.words, &format, width.max(10.0), f32::MAX)?;
            let mut start = 0;
            for piece in &text.pieces {
                let range = DWRITE_TEXT_RANGE {
                    startPosition: start,
                    length: piece.end - start,
                };
                layout.SetFontSize(piece.look.size, range)?;
                if piece.look.bold {
                    layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?;
                }
                if piece.look.italic {
                    layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?;
                }
                if piece.look.code {
                    layout.SetFontFamilyName(w!("Consolas"), range)?;
                }
                start = piece.end;
            }
            Ok(layout)
        }
    }

    /// How wide `text` is in one line.
    fn width(&self, text: &Text) -> Outcome<f32> {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `metrics` has room for the answer.
        unsafe { self.layout(text, 10_000.0)?.GetMetrics(&mut metrics)? };
        Ok(metrics.widthIncludingTrailingWhitespace)
    }

    fn set(&mut self, text: &Text, width: f32) -> Outcome<Vec<Line>> {
        let layout = self.layout(text, width)?;
        let drawn = Rc::new(RefCell::new(Vec::new()));
        let mut metrics = Vec::new();
        // SAFETY: the count comes first, and the list has that many places for the second call. The renderer lives through
        // the call that uses it.
        unsafe {
            let mut count = 0;
            let _ = layout.GetLineMetrics(None, &mut count);
            metrics.resize(count as usize, DWRITE_LINE_METRICS::default());
            layout.GetLineMetrics(Some(&mut metrics), &mut count)?;
            let renderer: IDWriteTextRenderer = Listener(drawn.clone()).into();
            layout.Draw(None, &renderer, 0.0, 0.0)?;
        }
        let mut lines: Vec<Line> = Vec::new();
        let mut tops = Vec::new();
        let mut top = 0.0;
        for line in &metrics {
            tops.push(top);
            top += line.height;
            lines.push(Line {
                height: line.height,
                items: Vec::new(),
            });
        }
        for run in drawn.take() {
            let index = tops.partition_point(|top| *top <= run.y).saturating_sub(1);
            if let Some(line) = lines.get_mut(index) {
                let top = tops[index];
                self.take(run, text, top, line)?;
            }
        }
        Ok(lines)
    }

    /// Adds `run` to the line at `top` that it is in, a part for each look.
    fn take(&mut self, run: Run, text: &Text, top: f32, line: &mut Line) -> Outcome<()> {
        let font = self.font(&run.face)?;
        let backwards = run.level % 2 == 1;
        // Where each letter begins; from right to left the first one ends there.
        let mut x = run.x;
        let places: Vec<(f32, f32)> = (run.advances.iter())
            .map(|advance| {
                let from = if backwards { x - advance } else { x };
                x = if backwards { from } else { x + advance };
                (from, *advance)
            })
            .collect();
        let mut start = 0;
        while start < run.clusters.len() {
            // One cluster: the characters that share the same letters.
            let first = usize::from(run.clusters[start]);
            let mut end = start + 1;
            while end < run.clusters.len() && usize::from(run.clusters[end]) == first {
                end += 1;
            }
            let after = run
                .clusters
                .get(end)
                .map_or(run.glyphs.len(), |next| usize::from(*next));
            let position = run.position + start as u32;
            let piece = text.pieces.partition_point(|piece| piece.end <= position);
            let words = String::from_utf16_lossy(&run.words[start..end]);
            start = end;
            let Some(piece) = text.pieces.get(piece) else { continue };
            let Some(places) = places.get(first..after.max(first)) else {
                continue;
            };
            let mut glyphs = Vec::new();
            for (offset, place) in places.iter().enumerate() {
                let (glyph, moved) = (run.glyphs[first + offset], run.offsets[first + offset]);
                let says = if offset == 0 { words.as_str() } else { "" };
                let number = self.fonts[font].number(glyph, says)?;
                let aside = if backwards {
                    -moved.advanceOffset
                } else {
                    moved.advanceOffset
                };
                glyphs.push((number, place.0 + aside, run.y - top - moved.ascenderOffset));
            }
            let left = places.iter().map(|place| place.0).fold(f32::MAX, f32::min);
            let width: f32 = places.iter().map(|place| place.1).sum();
            add(line, font, &run, piece, glyphs, (left, width, run.y - top));
        }
        Ok(())
    }

    fn font(&mut self, face: &IDWriteFontFace) -> Outcome<usize> {
        let key = key(face)?;
        if let Some(index) = self.fonts.iter().position(|font| font.key == key) {
            return Ok(index);
        }
        self.fonts.push(Font {
            key,
            face: face.clone(),
            mapper: GlyphRemapper::new(),
            glyphs: BTreeMap::new(),
        });
        Ok(self.fonts.len() - 1)
    }

    /// The whole PDF. Without `password` nothing in it can be read.
    pub fn finish(self, password: &str) -> Outcome<Vec<u8>> {
        let mut pdf = Document::with_version("1.7");
        let mut fonts = lopdf::Dictionary::new();
        for (index, font) in self.fonts.iter().enumerate() {
            let id = font.write(&mut pdf, index)?;
            fonts.set(format!("F{index}"), id);
        }
        let mut pictures = lopdf::Dictionary::new();
        for (index, picture) in self.pictures.into_iter().enumerate() {
            let head = dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Filter" => "DCTDecode", "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8, "Width" => picture.width, "Height" => picture.height,
            };
            let id = pdf.add_object(Stream::new(head, picture.jpeg).with_compression(false));
            pictures.set(format!("P{index}"), id);
        }
        let resources = pdf.add_object(dictionary! { "Font" => fonts, "XObject" => pictures });
        let tree = pdf.new_object_id();
        let ids: Vec<ObjectId> = self.pages.iter().map(|_| pdf.new_object_id()).collect();
        for (page, id) in self.pages.into_iter().zip(&ids) {
            let mut links = Vec::new();
            for (area, target) in page.links {
                let area: Vec<Object> = area.into_iter().map(real).collect();
                let mut link = dictionary! {
                    "Type" => "Annot", "Subtype" => "Link", "Rect" => area,
                    "Border" => vec![0.into(), 0.into(), 0.into()],
                };
                match target {
                    Target::Web(url) => {
                        let url = Object::string_literal(url);
                        link.set("A", dictionary! { "S" => "URI", "URI" => url });
                    }
                    Target::Part(part) => {
                        let Some((page, y)) = self.parts.get(part) else {
                            continue;
                        };
                        let place = vec![
                            ids[*page].into(),
                            "XYZ".into(),
                            Object::Null,
                            real(HEIGHT - y + 8.0),
                            Object::Null,
                        ];
                        link.set("Dest", place);
                    }
                }
                links.push(pdf.add_object(link).into());
            }
            let content = packed(dictionary! {}, page.content.into_bytes())?;
            let content = pdf.add_object(content);
            let page = dictionary! {
                "Type" => "Page", "Parent" => tree, "Resources" => resources, "Contents" => content,
                "MediaBox" => vec![0.into(), 0.into(), real(WIDTH), real(HEIGHT)],
                "Annots" => Object::Array(links),
            };
            pdf.objects.insert(*id, page.into());
        }
        let kids: Vec<Object> = ids.iter().map(|id| (*id).into()).collect();
        let node = dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids };
        pdf.objects.insert(tree, node.into());
        // Which kind of lock it has, for readers that go by the version.
        let more = dictionary! { "ADBE" => dictionary! { "BaseVersion" => "1.7", "ExtensionLevel" => 8 } };
        let catalog = pdf.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree, "Extensions" => more });
        pdf.trailer.set("Root", catalog);
        let id = Object::String(random::<16>()?.to_vec(), lopdf::StringFormat::Hexadecimal);
        pdf.trailer.set("ID", vec![id.clone(), id]);
        lock(&mut pdf, password)?;
        let mut out = Vec::new();
        pdf.save_to(&mut out)?;
        Ok(out)
    }
}

impl Font {
    /// The number of `glyph` in the PDF. `says` is the text it stands for.
    fn number(&mut self, glyph: u16, says: &str) -> Outcome<u16> {
        let number = self.mapper.remap(glyph);
        if let Some((_, known)) = self.glyphs.get_mut(&number) {
            if known.is_empty() {
                says.clone_into(known);
            }
            return Ok(number);
        }
        let (mut metrics, mut font) = (DWRITE_GLYPH_METRICS::default(), DWRITE_FONT_METRICS::default());
        // SAFETY: one glyph is asked for, and there is room for one answer each.
        unsafe {
            self.face.GetDesignGlyphMetrics(&glyph, 1, &mut metrics, false)?;
            self.face.GetMetrics(&mut font);
        }
        let width = metrics.advanceWidth as f32 * 1000.0 / f32::from(font.designUnitsPerEm.max(1));
        self.glyphs.insert(number, (width, says.to_owned()));
        Ok(number)
    }

    fn write(&self, pdf: &mut Document, index: usize) -> Outcome<ObjectId> {
        let letters = subsetter::subset(&data(&self.face)?, self.key.1, &self.mapper)?;
        let mut metrics = DWRITE_FONT_METRICS::default();
        // SAFETY: `metrics` has room for the answer.
        unsafe { self.face.GetMetrics(&mut metrics) };
        let part = |units: i32| (units * 1000 / i32::from(metrics.designUnitsPerEm.max(1))) as i64;
        let (above, below) = (part(metrics.ascent.into()), -part(metrics.descent.into()));
        let name = format!("AAAAA{}+Font{index}", char::from(b'A' + (index % 26) as u8));
        // Curves of the one kind or of the other.
        let other = letters.starts_with(b"OTTO");
        let length = letters.len() as i64;
        let head = match other {
            true => dictionary! { "Subtype" => "OpenType" },
            false => dictionary! { "Length1" => length },
        };
        let file = packed(head, letters)?;
        let file = pdf.add_object(file);
        let mut about = dictionary! {
            "Type" => "FontDescriptor", "FontName" => name.as_str(), "Flags" => 4, "ItalicAngle" => 0, "StemV" => 80,
            "Ascent" => above, "Descent" => below, "CapHeight" => part(metrics.capHeight.into()),
            "FontBBox" => vec![(-500).into(), below.into(), 2000.into(), above.into()],
        };
        about.set(if other { "FontFile3" } else { "FontFile2" }, file);
        let about = pdf.add_object(about);
        let widths: Vec<Object> = (0..self.mapper.num_gids())
            .map(|number| real(self.glyphs.get(&number).map_or(0.0, |glyph| glyph.0)))
            .collect();
        let mut below = dictionary! {
            "Type" => "Font", "Subtype" => if other { "CIDFontType0" } else { "CIDFontType2" },
            "BaseFont" => name.as_str(), "FontDescriptor" => about, "DW" => 0,
            "W" => vec![0.into(), widths.into()],
            "CIDSystemInfo" => dictionary! {
                "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"),
                "Supplement" => 0,
            },
        };
        if !other {
            below.set("CIDToGIDMap", "Identity");
        }
        let below = pdf.add_object(below);
        let says = packed(dictionary! {}, self.says().into_bytes())?;
        let says = pdf.add_object(says);
        Ok(pdf.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type0", "BaseFont" => name.as_str(), "Encoding" => "Identity-H",
            "DescendantFonts" => vec![below.into()], "ToUnicode" => says,
        }))
    }

    /// Which text the letters stand for, to copy it and to search in it.
    fn says(&self) -> String {
        let mut map = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) \
             /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
             1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        let known: Vec<_> = self.glyphs.iter().filter(|glyph| !glyph.1.1.is_empty()).collect();
        for part in known.chunks(100) {
            let _ = writeln!(map, "{} beginbfchar", part.len());
            for (number, (_, says)) in part {
                let _ = write!(map, "<{number:04X}> <");
                for unit in says.encode_utf16() {
                    let _ = write!(map, "{unit:04X}");
                }
                map.push_str(">\n");
            }
            map.push_str("endbfchar\n");
        }
        map.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        map
    }
}

/// Adds letters to `line`, together with those before them when they look the same. `place` is where they begin, how wide
/// they are and how low they stand.
fn add(line: &mut Line, font: usize, run: &Run, piece: &Piece, letters: Vec<(u16, f32, f32)>, place: (f32, f32, f32)) {
    let (x, width, base) = place;
    let color = piece.look.color;
    match line
        .items
        .iter_mut()
        .rev()
        .find(|item| matches!(item, Item::Letters { .. }))
    {
        Some(Item::Letters {
            font: known,
            size,
            color: before,
            glyphs,
        }) if (*known, *size, *before) == (font, run.size, color) => glyphs.extend(letters),
        _ => line.items.push(Item::Letters {
            font,
            size: run.size,
            color,
            glyphs: letters,
        }),
    }
    let mut bar = |y: f32| {
        let new = Item::Bar {
            x,
            y,
            width,
            height: run.size * 0.06,
            color,
        };
        let longer = line.items.iter_mut().find_map(|item| match item {
            Item::Bar {
                x: from, y: at, width, ..
            } if *at == y && (*from + *width - x).abs() < 0.1 => Some(width),
            _ => None,
        });
        match longer {
            Some(longer) => *longer += width,
            None => line.items.push(new),
        }
    };
    if piece.look.struck {
        bar(base - run.size * 0.28);
    }
    let Some(target) = &piece.target else { return };
    bar(base + run.size * 0.12);
    let longer = line.items.iter_mut().find_map(|item| match item {
        Item::Link {
            x: from,
            width,
            target: known,
        } if known == target && (*from + *width - x).abs() < 0.1 => Some(width),
        _ => None,
    });
    match longer {
        Some(longer) => *longer += width,
        None => line.items.push(Item::Link {
            x,
            width,
            target: target.clone(),
        }),
    }
}

/// Makes the columns fit into `room`: the wide ones give, the narrow ones keep what they need.
fn share(widths: &mut [f32], room: f32) {
    let mut open: Vec<usize> = (0..widths.len()).collect();
    let mut left = room;
    while !open.is_empty() && open.iter().map(|&i| widths[i]).sum::<f32>() > left {
        let even = left / open.len() as f32;
        let (narrow, wide): (Vec<usize>, Vec<usize>) = open.iter().partition(|&&i| widths[i] <= even);
        if narrow.is_empty() {
            for i in wide {
                widths[i] = even.max(COLUMN.min(room / widths.len() as f32));
            }
            return;
        }
        left -= narrow.iter().map(|&i| widths[i]).sum::<f32>();
        open = wide;
    }
}

/// The commands that show `glyphs` with their first line at `top` (from the lower edge of the page).
fn show(font: &Font, size: f32, glyphs: &[(u16, f32, f32)], left: f32, top: f32) -> String {
    let mut out = String::new();
    let mut open = false;
    // Where the last letter ended, and how low it stood.
    let mut pen = (f32::NAN, f32::NAN);
    for (number, x, y) in glyphs {
        let away = (pen.0 - x) * 1000.0 / size;
        if pen.1 != *y || !away.is_finite() || away.abs() > 3000.0 {
            if open {
                out.push_str("] TJ");
            }
            let _ = write!(out, " 1 0 0 1 {:.3} {:.3} Tm [", left + x, top - y);
            pen = (*x, *y);
            open = true;
        } else if away.abs() >= 1.0 {
            let _ = write!(out, "{away:.0}");
            pen.0 = *x;
        }
        let _ = write!(out, "<{number:04X}>");
        pen.0 += font.glyphs.get(number).map_or(0.0, |glyph| glyph.0) * size / 1000.0;
    }
    if open {
        out.push_str("] TJ");
    }
    out
}

fn real(number: f32) -> Object {
    Object::Real(number.into())
}

fn told(color: Color) -> String {
    let part = |shift: u32| (color.0 >> shift & 0xff) as f32 / 255.0;
    format!("{:.3} {:.3} {:.3}", part(16), part(8), part(0))
}

fn packed(head: lopdf::Dictionary, content: Vec<u8>) -> Outcome<Stream> {
    let mut stream = Stream::new(head, content);
    stream.compress()?;
    Ok(stream)
}

/// AES with 256 bits, the strongest lock a PDF can have. The key is made from the password in many steps, which slows down
/// whoever tries passwords.
fn lock(pdf: &mut Document, password: &str) -> Outcome<()> {
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let (key, owner) = (random::<32>()?, random::<32>()?);
    // Nobody needs the password of the owner, which only lifts limits.
    let owner: String = owner.iter().fold(String::new(), |mut all, byte| {
        let _ = write!(all, "{byte:02x}");
        all
    });
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: &owner,
        user_password: password,
        permissions: Permissions::all(),
    })?;
    pdf.encrypt(&state)?;
    Ok(())
}

/// Bytes nobody can guess.
pub fn random<const N: usize>() -> windows::core::Result<[u8; N]> {
    let mut bytes = [0; N];
    // SAFETY: Windows fills the array, whose length it gets.
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok()? };
    Ok(bytes)
}

fn key(face: &IDWriteFontFace) -> Outcome<(Vec<u8>, u32)> {
    // SAFETY: a font of TrueType or OpenType has one file. The key belongs to that file, which lives until the copy is made.
    unsafe {
        let mut file = None;
        face.GetFiles(&mut 1, Some(&mut file))?;
        let file = file.ok_or("a font without a file")?;
        let (mut key, mut size) = (std::ptr::null_mut(), 0);
        file.GetReferenceKey(&mut key, &mut size)?;
        let key = std::slice::from_raw_parts(key.cast::<u8>(), size as usize).to_vec();
        Ok((key, face.GetIndex()))
    }
}

/// The file of a font.
fn data(face: &IDWriteFontFace) -> Outcome<Vec<u8>> {
    // SAFETY: as in `key`. The stream lends its bytes until they are given back, which is after the copy.
    unsafe {
        let mut file = None;
        face.GetFiles(&mut 1, Some(&mut file))?;
        let file = file.ok_or("a font without a file")?;
        let (mut key, mut size) = (std::ptr::null_mut(), 0);
        file.GetReferenceKey(&mut key, &mut size)?;
        let stream = file.GetLoader()?.CreateStreamFromKey(key, size)?;
        let length = stream.GetFileSize()?;
        let (mut start, mut lent) = (std::ptr::null_mut(), std::ptr::null_mut());
        stream.ReadFileFragment(&mut start, 0, length, &mut lent)?;
        let data = std::slice::from_raw_parts(start.cast::<u8>(), length as usize).to_vec();
        stream.ReleaseFileFragment(lent);
        Ok(data)
    }
}

/// Letters of one font in a row, as DirectWrite tells them.
struct Run {
    face: IDWriteFontFace,
    size: f32,
    x: f32,
    y: f32,
    level: u32,
    glyphs: Vec<u16>,
    advances: Vec<f32>,
    offsets: Vec<DWRITE_GLYPH_OFFSET>,
    /// The text they stand for, where it is, and for each character its first letter.
    words: Vec<u16>,
    position: u32,
    clusters: Vec<u16>,
}

/// Writes down what a layout draws.
#[implement(IDWriteTextRenderer)]
struct Listener(Rc<RefCell<Vec<Run>>>);

impl IDWritePixelSnapping_Impl for Listener_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> windows::core::Result<BOOL> {
        Ok(true.into())
    }

    fn GetCurrentTransform(
        &self,
        _: *const core::ffi::c_void,
        transform: *mut DWRITE_MATRIX,
    ) -> windows::core::Result<()> {
        // SAFETY: DirectWrite gives room for one matrix.
        unsafe {
            transform.write(DWRITE_MATRIX {
                m11: 1.0,
                m22: 1.0,
                ..Default::default()
            });
        }
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const core::ffi::c_void) -> windows::core::Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for Listener_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const core::ffi::c_void,
        x: f32,
        y: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        about: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<IUnknown>,
    ) -> windows::core::Result<()> {
        // SAFETY: DirectWrite lends both for this call. Each list is null or has the length told beside it.
        unsafe {
            let (run, about) = (&*run, &*about);
            let Some(face) = run.fontFace.as_ref() else {
                return Ok(());
            };
            let count = run.glyphCount as usize;
            let length = about.stringLength as usize;
            self.0.borrow_mut().push(Run {
                face: face.clone(),
                size: run.fontEmSize,
                x,
                y,
                level: run.bidiLevel,
                glyphs: listed(run.glyphIndices, count),
                advances: listed(run.glyphAdvances, count),
                offsets: listed(run.glyphOffsets, count),
                words: listed(about.string.0, length),
                position: about.textPosition,
                clusters: listed(about.clusterMap, length),
            });
        }
        Ok(())
    }

    // Lines are drawn by `add`.
    fn DrawUnderline(
        &self,
        _: *const core::ffi::c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Ref<IUnknown>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _: *const core::ffi::c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        _: *const core::ffi::c_void,
        _: f32,
        _: f32,
        _: Ref<IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

/// A copy of the `count` items at `start`, or as many empty ones when there is no list.
///
/// # Safety
///
/// `start` is null or points to `count` items.
unsafe fn listed<T: Copy + Default>(start: *const T, count: usize) -> Vec<T> {
    if start.is_null() {
        return vec![T::default(); count];
    }
    // SAFETY: the caller vouches for the length.
    unsafe { std::slice::from_raw_parts(start, count) }.to_vec()
}
