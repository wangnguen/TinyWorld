//! Ghi chú dán lên màn hình (nút "Dán lên màn hình" trong cửa sổ Ghi chú, `Note::sticky`): mỗi ghi chú một tờ giấy
//! nhớ nằm cố định trên overlay, dưới các pet. Vẽ như bubble (`bubble.rs`): nền kem viền tím đậm bo góc, bóng đổ xuống;
//! dải màu nhóm ở trên, tiêu đề đậm, nút × gỡ xuống. Chữ Markdown rút gọn thành dòng (`lines_of`): tiêu đề đậm, gạch đầu
//! dòng, ô tích bấm được; dài quá thì cắt, thêm "…".
//!
//! Kéo tờ giấy để dời chỗ (lưu ở `stickies.json`, không đổi lúc sửa của ghi chú); bấm ô tích là tích; bấm × là gỡ xuống;
//! bấm chỗ khác là mở cửa sổ Ghi chú ở đúng ghi chú đó (`app.rs`).
//!
//! The eye on a sheet keeps it out of the way: then only the eye takes the mouse. The rest lets it through to the window
//! behind, and fades while the pointer is there.

use crate::gfx::{Color, Gfx, Group, Layer, rect};
use crate::sim::Point;
use crate::sim::terrain::Bounds;
use anyhow::Result;
use image::RgbaImage;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tinyworld_backend::notes::{NotesState, check_item, is_note_image_reference, read_note_image};
use windows::Win32::Graphics::Direct2D::{D2D1_INTERPOLATION_MODE_LINEAR, D2D1_ROUNDED_RECT, ID2D1Bitmap1};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_WEIGHT_BOLD, DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::core::BOOL;

/// Bề ngang tờ giấy, cao nhất (CSS pixel, cả viền).
const WIDTH: f64 = 210.0;
const MAX_HEIGHT: f64 = 300.0;
const BORDER: f64 = 2.0;
/// Dải màu nhóm ở mép trên (trong viền).
const STRIP: f64 = 5.0;
const PAD: f64 = 9.0;
/// Hàng tiêu đề (chữ đậm và nút ×).
const HEADER: f64 = 20.0;
const CLOSE: f64 = 16.0;
const BUTTON_GAP: f64 = 6.0;
const RADIUS: f64 = 8.0;
const SHADOW: f64 = 3.0;
const FONT: f32 = 12.5;
const LINE: f32 = FONT * 1.4;
const TITLE_FONT: f32 = 13.0;
/// Ô tích vuông cạnh chừng này, cách chữ chừng này.
const BOX: f64 = 12.0;
const BOX_GAP: f64 = 6.0;
/// Khoảng trống của một dòng trống, và lùi vào mỗi bậc gạch đầu dòng.
const GAP: f64 = 5.0;
const INDENT: f64 = 12.0;
/// Ô bảng: lề trong (ngang, dọc).
const CELL_PAD_X: f64 = 4.0;
const CELL_PAD_Y: f64 = 2.0;
/// Ảnh trên tờ giấy cao nhất chừng này (CSS pixel). Luồng nền thu ảnh về cỡ đủ cho màn hình 300% trước khi gửi về.
const IMAGE_HEIGHT: f64 = 120.0;
const IMAGE_MAX_SCALE: f64 = 3.0;
/// Một nấc lăn chuột cuộn chừng này (CSS pixel, khoảng 3 dòng); thanh cuộn rộng, ngắn nhất chừng này.
const SCROLL_STEP: f64 = 52.0;
const SCROLLBAR: f64 = 3.0;
const SCROLLBAR_MIN: f64 = 18.0;
/// Tờ mới chưa có chỗ: tìm chỗ trống theo cột từ mép phải (cách mép, cách nhau chừng này), dò xuống từng bước;
/// hết chỗ thì xếp lệch dần.
const MARGIN: f64 = 16.0;
const SPACING: f64 = 10.0;
const STEP: f64 = 8.0;
const CASCADE: f64 = 26.0;
/// Con trỏ đi quá chừng này (CSS pixel) từ lúc bấm thì là kéo, không phải bấm.
pub const DRAG_SLOP: f64 = 4.0;
const INK: Color = Color::hex(0x2a2340, 1.0);
const PAPER: Color = Color::hex(0xfffaf0, 1.0);
const MUTED: Color = Color::hex(0x7d7395, 1.0);
const HOT: Color = Color::hex(0xffe08a, 1.0);
const TRASH_HOT: Color = Color::hex(0xffd6d6, 1.0);
/// Nút "Xoá?" (bấm thùng rác lần đầu): nền đỏ, chữ trắng.
const TRASH_CONFIRM: Color = Color::hex(0xd9485f, 1.0);
const TABLE_HEAD: Color = Color::hex(0xf1e8d8, 1.0);
const DONE: Color = Color::hex(0x5fbf8a, 1.0);
const LINK: Color = Color::hex(0x235bb3, 1.0);
const LINK_HOT: Color = Color::hex(0x154382, 1.0);
const FADE_SECONDS: f32 = 0.15;
/// The eye: open on a sheet that stays as it is, crossed out on one that fades below the pointer.
const EYE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><g fill="none" stroke="#2a2340" stroke-width="1.25" stroke-linejoin="round"><path d="M1.8 8C3.4 5.3 5.4 4 8 4s4.6 1.3 6.2 4c-1.6 2.7-3.6 4-6.2 4S3.4 10.7 1.8 8z"/><circle cx="8" cy="8" r="1.9"/></g></svg>"##;
const EYE_OFF: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><g fill="none" stroke="#2a2340" stroke-width="1.25" stroke-linejoin="round" stroke-linecap="round"><path d="M1.8 8C3.4 5.3 5.4 4 8 4s4.6 1.3 6.2 4c-1.6 2.7-3.6 4-6.2 4S3.4 10.7 1.8 8z"/><path d="M3.6 13 12.4 3"/></g></svg>"##;
/// How much is seen of a sheet with the pointer on it, as with the music corner.
const ASIDE: f32 = 0.2;

/// Một dòng của tờ giấy (Markdown đã rút gọn).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    Text {
        text: Inline,
        bold: bool,
        muted: bool,
        indent: u8,
    },
    /// Ô tích ở dòng `source` (đếm từ 0) của chữ gốc.
    Check {
        text: Inline,
        done: bool,
        source: usize,
    },
    Image(String),
    /// Bảng: hàng đầu là tiêu đề, mọi hàng cùng số ô.
    Table(Vec<Vec<Inline>>),
    Gap,
}

/// Phần của tờ giấy dưới con trỏ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Body,
    Close,
    Delete,
    Eye,
    /// Ô tích ở dòng này của chữ gốc.
    Check(usize),
    Link(usize, usize),
}

/// Chữ Markdown thành các dòng của tờ giấy: dòng trống liền nhau gộp một, bỏ dòng trống đầu và cuối.
fn lines_of(markdown: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut fence = false;
    let raws: Vec<&str> = markdown.split('\n').map(|raw| raw.trim_end_matches('\r')).collect();
    // Các dòng đã gộp vào bảng phía trên.
    let mut skip_to = 0;
    for (i, &raw) in raws.iter().enumerate() {
        if i < skip_to {
            continue;
        }
        let trimmed = raw.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            out.push(Line::Text {
                text: Inline::text(raw),
                bold: false,
                muted: true,
                indent: 0,
            });
            continue;
        }
        if is_table_rule(trimmed) {
            continue;
        }
        // Bảng: dòng `| a | b |` ngay trên dòng `|---|---|`. Vẽ thành bảng như cửa sổ Ghi chú, kể cả bảng to có từ trước
        // (ô sửa chỉ không cho tạo bảng to hơn giới hạn).
        if trimmed.starts_with('|') && raws.get(i + 1).is_some_and(|next| is_table_rule(next.trim())) {
            let end = raws[i + 2..]
                .iter()
                .position(|r| !r.trim().starts_with('|'))
                .map_or(raws.len(), |n| i + 2 + n);
            let columns = table_cells(trimmed).len();
            let rows = std::iter::once(trimmed)
                .chain(raws[i + 2..end].iter().map(|r| r.trim()))
                .map(|row| {
                    let mut cells: Vec<Inline> = table_cells(row)
                        .into_iter()
                        .map(|cell| Inline::parse("", cell))
                        .collect();
                    cells.resize(columns, Inline::default());
                    cells
                })
                .collect();
            out.push(Line::Table(rows));
            skip_to = end;
            continue;
        }
        let indent = u8::try_from((raw.len() - raw.trim_start().len()) / 2)
            .unwrap_or(0)
            .min(3);
        let mut line = if trimmed.is_empty() || is_rule(trimmed) {
            Line::Gap
        } else if let Some((done, text)) = check_item(raw) {
            Line::Check {
                text: Inline::parse("", text),
                done,
                source: i,
            }
        } else if let Some(text) = heading(trimmed) {
            Line::Text {
                text: Inline::parse("", text),
                bold: true,
                muted: false,
                indent: 0,
            }
        } else if let Some(text) = ["- ", "* ", "+ "].iter().find_map(|b| trimmed.strip_prefix(b)) {
            Line::Text {
                text: Inline::parse("• ", text),
                bold: false,
                muted: false,
                indent,
            }
        } else if let Some((n, text)) = ordered(trimmed) {
            Line::Text {
                text: Inline::parse(&format!("{n}. "), text),
                bold: false,
                muted: false,
                indent,
            }
        } else if let Some(text) = trimmed.strip_prefix('>') {
            Line::Text {
                text: Inline::parse("", text.trim_start()),
                bold: false,
                muted: true,
                indent: 0,
            }
        } else if trimmed.starts_with('|') {
            Line::Text {
                text: Inline::parse("", &table_cells(trimmed).join("  ·  ")),
                bold: false,
                muted: false,
                indent: 0,
            }
        } else {
            Line::Text {
                text: Inline::parse("", trimmed),
                bold: false,
                muted: false,
                indent: 0,
            }
        };
        let images = match &mut line {
            Line::Text { text, .. } | Line::Check { text, .. } => std::mem::take(&mut text.images),
            _ => Vec::new(),
        };
        if matches!(&line, Line::Text { text, .. } if text.value.trim().is_empty()) {
            line = Line::Gap;
        }
        if line == Line::Gap && !images.is_empty() {
            out.extend(images.into_iter().map(Line::Image));
            continue;
        }
        if line == Line::Gap && matches!(out.last(), None | Some(Line::Gap)) {
            continue;
        }
        out.push(line);
        out.extend(images.into_iter().map(Line::Image));
    }
    while out.last() == Some(&Line::Gap) {
        out.pop();
    }
    out
}

fn is_rule(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3 && ['-', '*', '_'].iter().any(|&m| compact.chars().all(|c| c == m))
}

fn is_table_rule(line: &str) -> bool {
    line.starts_with('|') && line.contains('-') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// Chữ trong từng ô của dòng bảng `| a | b |` (đã bỏ khoảng trắng hai đầu). `\|` là dấu `|` trong ô, không phải chỗ
/// chia ô; để nguyên cho `Inline::parse` bỏ dấu `\`.
fn table_cells(line: &str) -> Vec<&str> {
    let inner = line.trim().strip_prefix('|').unwrap_or(line);
    let inner = if inner.ends_with('|') && !inner.ends_with("\\|") {
        &inner[..inner.len() - 1]
    } else {
        inner
    };
    let mut cells = Vec::new();
    let mut start = 0;
    let mut escaped = false;
    for (i, c) in inner.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '|' if !escaped => {
                cells.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => escaped = false,
        }
        if c == '|' {
            escaped = false;
        }
    }
    cells.push(inner[start..].trim());
    cells
}

fn heading(line: &str) -> Option<&str> {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    (1..=6)
        .contains(&hashes)
        .then(|| line[hashes..].strip_prefix(' '))
        .flatten()
}

fn ordered(line: &str) -> Option<(&str, &str)> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = line.get(digits..)?;
    let text = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))?;
    (digits > 0 && digits <= 3).then(|| (&line[..digits], text))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Link {
    // DirectWrite đếm vị trí theo UTF-16.
    start: u32,
    end: u32,
    url: String,
}

/// Kiểu chữ của một đoạn (vị trí UTF-16 như `Link`): `**đậm**`, `*nghiêng*`, `~~gạch~~`, `` `code` ``.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Bold,
    Italic,
    Strike,
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Span {
    start: u32,
    end: u32,
    style: Style,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Inline {
    value: String,
    links: Vec<Link>,
    images: Vec<String>,
    styles: Vec<Span>,
}

impl Inline {
    fn text(value: &str) -> Self {
        Self {
            value: value.to_owned(),
            ..Self::default()
        }
    }

    fn parse(prefix: &str, markdown: &str) -> Self {
        let mut out = Self::text(prefix);
        let mut position = prefix.encode_utf16().count() as u32;
        let mut link = None;
        let mut local_image = false;
        // Kiểu chữ đang mở: chỗ bắt đầu.
        let mut open: Vec<(Style, u32)> = Vec::new();
        let close = |out: &mut Self, open: &mut Vec<(Style, u32)>, style: Style, end: u32| {
            if let Some(i) = open.iter().rposition(|(s, _)| *s == style) {
                let (_, start) = open.remove(i);
                if start < end {
                    out.styles.push(Span { start, end, style });
                }
            }
        };
        for event in Parser::new_ext(markdown, Options::ENABLE_STRIKETHROUGH) {
            match event {
                Event::Start(Tag::Strong) => open.push((Style::Bold, position)),
                Event::Start(Tag::Emphasis) => open.push((Style::Italic, position)),
                Event::Start(Tag::Strikethrough) => open.push((Style::Strike, position)),
                Event::End(TagEnd::Strong) => close(&mut out, &mut open, Style::Bold, position),
                Event::End(TagEnd::Emphasis) => close(&mut out, &mut open, Style::Italic, position),
                Event::End(TagEnd::Strikethrough) => close(&mut out, &mut open, Style::Strike, position),
                Event::Code(text) if !local_image => {
                    let start = position;
                    out.value.push_str(&text);
                    position += text.encode_utf16().count() as u32;
                    out.styles.push(Span {
                        start,
                        end: position,
                        style: Style::Code,
                    });
                }
                Event::Start(Tag::Link { dest_url, .. })
                    if dest_url.starts_with("https://") || dest_url.starts_with("http://") =>
                {
                    link = Some((position, dest_url.into_string()));
                }
                Event::End(TagEnd::Link) => {
                    if let Some((start, url)) = link.take().filter(|(start, _)| *start < position) {
                        out.links.push(Link {
                            start,
                            end: position,
                            url,
                        });
                    }
                }
                Event::Start(Tag::Image { dest_url, .. }) if is_note_image_reference(&dest_url) => {
                    out.images.push(dest_url.into_string());
                    local_image = true;
                }
                Event::End(TagEnd::Image) => local_image = false,
                Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) if !local_image => {
                    out.value.push_str(&text);
                    position += text.encode_utf16().count() as u32;
                }
                _ => {}
            }
        }
        out
    }

    /// Đặt kiểu chữ (đậm, nghiêng, gạch, code) lên `layout` dàn từ `value`.
    fn apply_styles(&self, layout: &IDWriteTextLayout) -> Result<()> {
        for span in &self.styles {
            let range = DWRITE_TEXT_RANGE {
                startPosition: span.start,
                length: span.end - span.start,
            };
            // SAFETY: takes plain values and a constant name that ends in 0; a range past the end of the text only
            // styles what is there.
            unsafe {
                match span.style {
                    Style::Bold => layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?,
                    Style::Italic => layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?,
                    Style::Strike => layout.SetStrikethrough(true, range)?,
                    Style::Code => layout.SetFontFamilyName(windows::core::w!("Consolas"), range)?,
                }
            }
        }
        Ok(())
    }
}

/// Dòng đã dàn chữ: chỗ (CSS pixel, tính từ góc trên trái tờ giấy) và cỡ.
#[derive(Default)]
struct Row {
    y: f64,
    height: f64,
    layout: Option<IDWriteTextLayout>,
    x: f64,
    muted: bool,
    check: Option<(usize, bool)>,
    links: Vec<Link>,
    image: Option<(ID2D1Bitmap1, f64, f64)>,
    /// Một hàng bảng: chữ từng ô (cách mép trái tờ giấy) và đường kẻ.
    cells: Vec<(f64, IDWriteTextLayout)>,
    table: Option<TableEdge>,
}

/// Đường kẻ của một hàng bảng (CSS pixel, tính từ góc trên trái tờ giấy).
struct TableEdge {
    left: f64,
    width: f64,
    /// Chỗ kẻ dọc giữa các ô.
    splits: Vec<f64>,
    header: bool,
    last: bool,
}

impl Row {
    fn text(gfx: &Gfx, text: &Inline, format: &IDWriteTextFormat, x: f64, y: f64, width: f64, px: f64) -> Result<Self> {
        let (layout, _, height) = gfx.layout(&text.value, format, (width * px) as f32)?;
        // Kiểu chữ trước khi đo lại chiều cao: chữ đậm, chữ code rộng hơn có thể xuống dòng khác.
        text.apply_styles(&layout)?;
        let height = if text.styles.is_empty() {
            height
        } else {
            measured_height(&layout)?
        };
        for link in &text.links {
            // SAFETY: takes plain values.
            unsafe { layout.SetUnderline(true, link.range())? };
        }
        Ok(Self {
            x,
            y,
            height: f64::from(height) / px,
            layout: Some(layout),
            links: text.links.clone(),
            ..Self::default()
        })
    }
}

/// Chiều cao (pixel màn hình) của `layout` sau khi đổi kiểu chữ.
fn measured_height(layout: &IDWriteTextLayout) -> Result<f32> {
    let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    // SAFETY: `metrics` has room for the answer.
    unsafe { layout.GetMetrics(&mut metrics)? };
    Ok(metrics.height)
}

impl Link {
    fn range(&self) -> DWRITE_TEXT_RANGE {
        DWRITE_TEXT_RANGE {
            startPosition: self.start,
            length: self.end - self.start,
        }
    }
}

/// Thứ quyết định hình của tờ giấy (đổi thì dàn chữ lại).
#[derive(Clone, PartialEq, Eq)]
struct Look {
    title: String,
    color: u32,
    text: String,
}

/// How a sheet is seen.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Show {
    Full,
    /// The pointer is on it and goes to what is behind.
    Aside,
}

impl Show {
    fn opacity(self) -> f32 {
        match self {
            Self::Full => 1.0,
            Self::Aside => ASIDE,
        }
    }
}

/// An opacity on its way (`Gfx::fade`).
struct Fade {
    from: f32,
    to: f32,
    start: Instant,
}

impl Fade {
    fn at(&self, now: Instant) -> f32 {
        let part = now.saturating_duration_since(self.start).as_secs_f32() / FADE_SECONDS;
        let left = 1.0 - part.min(1.0);
        self.to + (self.from - self.to) * left * left
    }
}

/// What `stickies.json` keeps of a sheet: where it is, and `true` when it lets the mouse through.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum Place {
    Solid(f64, f64),
    Through(f64, f64, bool),
}

impl Place {
    fn new(at: Point, through: bool) -> Self {
        let (x, y) = (at.x.round(), at.y.round());
        if through {
            Self::Through(x, y, true)
        } else {
            Self::Solid(x, y)
        }
    }

    fn read(self) -> (Point, bool) {
        match self {
            Self::Solid(x, y) => (Point { x, y }, false),
            Self::Through(x, y, through) => (Point { x, y }, through),
        }
    }
}

struct Card {
    id: String,
    layer: Layer,
    /// The mouse goes through all but the eye.
    through: bool,
    show: Show,
    fade: Fade,
    look: Look,
    /// Góc trên trái (CSS pixel của overlay).
    at: Point,
    /// Đã có chỗ (đã lưu, hay đã tìm chỗ trống); chưa thì `place` tìm.
    placed: bool,
    height: f64,
    title: Option<IDWriteTextLayout>,
    rows: Vec<Row>,
    /// Đã dàn chữ cho chừng này pixel màn hình mỗi CSS pixel.
    built: Option<f64>,
    /// The last drawing: the part that was lit, screen pixels for each CSS pixel, whether it asked "Xoá?", how far it was
    /// scrolled, and whether the mouse went through.
    drawn: Option<(Option<Part>, f64, bool, f64, bool)>,
    /// Chữ bắt đầu ở `top`, hết ở `content` (CSS pixel, chưa cuộn); dài hơn tờ giấy thì lăn chuột để cuộn `scroll`.
    top: f64,
    content: f64,
    scroll: f64,
    /// Ảnh ghi chú tờ này dùng (để biết dàn lại tờ nào khi ảnh đọc xong).
    images: Vec<String>,
    /// Đã bấm thùng rác một lần: nút thành "Xoá?", bấm lần nữa mới xoá; chuột rời nút thì thôi.
    confirm_delete: bool,
    /// Chữ "Xoá?" và bề ngang (CSS pixel).
    delete_label: Option<(IDWriteTextLayout, f64)>,
}

/// Báo vòng lặp chính khi luồng nền đọc xong một ảnh ghi chú (`None`: không đọc được).
pub type ImageReady = Arc<dyn Fn(String, Option<RgbaImage>) + Send + Sync>;

enum ImageSlot {
    /// Đang giải mã ở luồng nền; cỡ ảnh gốc đọc trước từ đầu file PNG để tờ giấy chừa đúng chỗ, không cao lên đè tờ
    /// khác khi ảnh hiện ra.
    Loading(Option<(u32, u32)>),
    Ready(RgbaImage),
    Failed,
}

/// Cỡ (CSS pixel) của ảnh `width`×`height` trên tờ giấy: vừa bề ngang `max_width`, không cao quá `IMAGE_HEIGHT`, không
/// phóng to.
fn fit_image(width: u32, height: u32, max_width: f64, px: f64) -> (u32, u32) {
    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let scale = (max_width * px / w).min(IMAGE_HEIGHT * px / h).min(1.0);
    (((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1))
}

/// Ảnh ghi chú đã thu nhỏ, theo tên file. Đọc và giải mã PNG (tới 4 MB) ở luồng nền để pet không giật; một ảnh dán ở
/// nhiều tờ chỉ giải mã một lần.
struct Images {
    slots: HashMap<String, ImageSlot>,
    data_dir: PathBuf,
    ready: ImageReady,
}

impl Images {
    /// Ảnh `reference` nếu đã có; chưa có thì bắt đầu đọc ở luồng nền.
    fn get(&mut self, reference: &str) -> &ImageSlot {
        if !self.slots.contains_key(reference) {
            let size = is_note_image_reference(reference)
                .then(|| {
                    image::ImageReader::open(self.data_dir.join(reference))
                        .ok()?
                        .with_guessed_format()
                        .ok()?
                        .into_dimensions()
                        .ok()
                })
                .flatten();
            self.slots.insert(reference.to_owned(), ImageSlot::Loading(size));
            let (dir, reference, ready) = (self.data_dir.clone(), reference.to_owned(), self.ready.clone());
            std::thread::spawn(move || {
                let largest = (Card::content_width() * IMAGE_MAX_SCALE) as u32;
                let image = read_note_image(&dir, &reference)
                    .ok()
                    .and_then(|bytes| image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok())
                    .map(|image| {
                        // `thumbnail` phóng to cả ảnh nhỏ: chỉ thu ảnh to hơn cỡ cần.
                        let tallest = (IMAGE_HEIGHT * IMAGE_MAX_SCALE) as u32;
                        if image.width() > largest || image.height() > tallest {
                            image.thumbnail(largest, tallest).into_rgba8()
                        } else {
                            image.into_rgba8()
                        }
                    });
                ready(reference, image);
            });
        }
        &self.slots[reference]
    }
}

/// Marks the sheet of a task of the work site (`app/work.rs`), which is no note.
const WORK: &str = "work:";

pub fn work_id(task: u64) -> String {
    format!("{WORK}{task}")
}

/// The task the sheet `id` is about, `None` for a note.
pub fn work_of(id: &str) -> Option<u64> {
    id.strip_prefix(WORK)?.parse().ok()
}

pub struct Stickies {
    group: Group,
    cards: Vec<Card>,
    hot: Option<(String, Part)>,
    /// By the id of the note (`stickies.json`).
    places: HashMap<String, Place>,
    data_dir: PathBuf,
    images: Images,
}

impl Stickies {
    /// `ready`: gọi từ luồng nền khi đọc xong một ảnh; vòng lặp chính chuyển nó cho `image_loaded`.
    pub fn new(gfx: &Gfx, data_dir: &Path, ready: ImageReady) -> Result<Self> {
        let places = std::fs::read(data_dir.join("stickies.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Ok(Self {
            group: gfx.group()?,
            cards: Vec::new(),
            hot: None,
            places,
            data_dir: data_dir.to_owned(),
            images: Images {
                slots: HashMap::new(),
                data_dir: data_dir.to_owned(),
                ready,
            },
        })
    }

    /// The eye of the sheet `id` was pressed.
    pub fn toggle_through(&mut self, id: &str) {
        if let Some(card) = self.cards.iter_mut().find(|card| card.id == id) {
            card.through = !card.through;
            self.save_places();
        }
    }

    /// The front sheet that takes the mouse at `point`.
    fn front(&self, point: Point) -> Option<usize> {
        (self.cards.iter()).rposition(|card| card.contains(point) && card.solid(point))
    }

    /// Fades the sheets that let the mouse through where the pointer is. `point` is `None` while it has nothing to do with
    /// them. Returns whether something changed.
    pub fn follow(&mut self, point: Option<Point>) -> bool {
        let front = point.and_then(|point| self.front(point));
        let mut changed = false;
        for (index, card) in self.cards.iter_mut().enumerate() {
            let over = point.is_some_and(|point| card.contains(point) && !card.solid(point));
            // One that lies below the sheet in use is not in the way of anything.
            let show = if over && front.is_none_or(|front| front < index) {
                Show::Aside
            } else {
                Show::Full
            };
            changed |= show != card.show;
            card.show = show;
        }
        changed
    }

    /// Luồng nền đã đọc xong ảnh `reference`: dàn lại các tờ có ảnh đó. `true` nếu cần vẽ lại.
    pub fn image_loaded(&mut self, reference: String, image: Option<RgbaImage>) -> bool {
        let Some(slot) = self.images.slots.get_mut(&reference) else {
            // Không tờ nào còn dùng ảnh này.
            return false;
        };
        *slot = image.map_or(ImageSlot::Failed, ImageSlot::Ready);
        let mut changed = false;
        for card in self.cards.iter_mut().filter(|card| card.images.contains(&reference)) {
            card.built = None;
            changed = true;
        }
        changed
    }

    /// Lăn chuột `delta` (`WHEEL_DELTA` = 120 mỗi nấc, dương là lăn lên) khi con trỏ ở `point`: cuộn chữ của tờ trên cùng
    /// dưới con trỏ. `true` nếu có cuộn (cần vẽ lại).
    pub fn scroll(&mut self, point: Point, delta: f64) -> bool {
        let Some(front) = self.front(point) else {
            return false;
        };
        let card = &mut self.cards[front];
        let next = (card.scroll - delta / 120.0 * SCROLL_STEP).clamp(0.0, card.max_scroll());
        let changed = next != card.scroll;
        card.scroll = next;
        changed
    }

    /// Bấm thùng rác trên tờ `id`: lần đầu đổi thành "Xoá?" (trả `false`), bấm lần nữa thì trả `true` (xoá thật).
    pub fn confirm_delete(&mut self, id: &str) -> bool {
        let Some(card) = self.cards.iter_mut().find(|card| card.id == id) else {
            return false;
        };
        if card.confirm_delete {
            return true;
        }
        card.confirm_delete = true;
        false
    }

    /// Tạo lại trên thiết bị GPU mới (giữ chỗ đặt); gọi `sync` sau đó.
    pub fn rebuild(&mut self, gfx: &Gfx) -> Result<()> {
        self.cards.clear();
        self.hot = None;
        self.group = gfx.group()?;
        Ok(())
    }

    /// Hiện đúng các ghi chú đang dán trong `state`: thêm tờ mới, bỏ tờ đã gỡ, chữ đổi thì dàn lại.
    pub fn sync(&mut self, gfx: &Gfx, state: &NotesState, bounds: &Bounds) -> Result<()> {
        let wanted: Vec<_> = state.notes.iter().filter(|n| n.sticky).collect();
        let group = &self.group;
        self.cards.retain(|card| {
            let keep = wanted.iter().any(|n| n.id == card.id);
            if !keep {
                group.remove_layer(&card.layer);
            }
            keep
        });
        for note in wanted {
            let color = note
                .group
                .as_ref()
                .and_then(|id| state.groups.iter().find(|g| &g.id == id))
                .and_then(|g| u32::from_str_radix(g.color.trim_start_matches('#'), 16).ok())
                .unwrap_or(0x8ab4ff);
            let look = Look {
                title: note.title.trim().to_owned(),
                color,
                text: note.text.clone(),
            };
            if let Some(card) = self.cards.iter_mut().find(|c| c.id == note.id) {
                if card.look != look {
                    card.look = look;
                    card.built = None;
                }
                continue;
            }
            // Chưa có chỗ đã lưu: tìm chỗ trống lúc đã biết chiều cao (`place`).
            let (saved, through) = match self.places.get(&note.id) {
                Some(place) => (Some(place.read().0), place.read().1),
                None => (None, false),
            };
            let at = saved.unwrap_or(Point {
                x: bounds.right - WIDTH - MARGIN,
                y: bounds.top + MARGIN,
            });
            // `place` brings it up.
            let layer = gfx.layer(Some(&self.group))?;
            layer.set_opacity(0.0)?;
            self.cards.push(Card {
                id: note.id.clone(),
                layer,
                through,
                show: Show::Full,
                fade: Fade {
                    from: 0.0,
                    to: 0.0,
                    start: Instant::now(),
                },
                look,
                at,
                placed: saved.is_some(),
                height: 0.0,
                title: None,
                rows: Vec::new(),
                built: None,
                drawn: None,
                images: Vec::new(),
                confirm_delete: false,
                delete_label: None,
                top: 0.0,
                content: 0.0,
                scroll: 0.0,
            });
        }
        Ok(())
    }

    /// Dàn chữ (nếu cần), vẽ lại tờ nào đổi và đặt đúng chỗ, không ra khỏi `bounds`.
    pub fn place(&mut self, gfx: &Gfx, bounds: &Bounds, px: f64) -> Result<()> {
        for card in &mut self.cards {
            if card.built != Some(px) {
                card.build(gfx, px, &mut self.images)?;
                card.drawn = None;
            }
        }
        // Bỏ ảnh không tờ nào còn dùng (ảnh đang đọc dở cũng bỏ: đọc xong thì `image_loaded` không nhận).
        let used: HashSet<&String> = self.cards.iter().flat_map(|card| &card.images).collect();
        self.images.slots.retain(|reference, _| used.contains(reference));
        // Tờ mới: chỗ trống đầu tiên không đè lên tờ nào đã có chỗ, rồi lưu lại.
        let mut placed_any = false;
        for i in 0..self.cards.len() {
            if self.cards[i].placed {
                continue;
            }
            let taken: Vec<(Point, f64)> = self
                .cards
                .iter()
                .filter(|c| c.placed)
                .map(|c| (c.at, c.height))
                .collect();
            let card = &mut self.cards[i];
            card.at = free_spot(&taken, card.height, bounds, i);
            card.placed = true;
            placed_any = true;
        }
        if placed_any {
            self.save_places();
        }
        for card in &mut self.cards {
            card.at = clamp(card.at, card.height, bounds);
            let hot = self
                .hot
                .as_ref()
                .filter(|(id, _)| *id == card.id)
                .map(|(_, part)| *part);
            let resized = card.layer.resize(
                gfx,
                (WIDTH * px).ceil() as u32,
                ((card.height + SHADOW) * px).ceil() as u32,
            )?;
            let look = Some((hot, px, card.confirm_delete, card.scroll, card.through));
            if resized || card.drawn != look {
                card.drawn = look;
                card.draw(hot, px)?;
            }
            card.layer
                .move_to((card.at.x * px).round() as f32, (card.at.y * px).round() as f32)?;
            let to = card.show.opacity();
            if card.fade.to != to {
                let start = Instant::now();
                let from = card.fade.at(start);
                gfx.fade(&card.layer, from, to, FADE_SECONDS)?;
                card.fade = Fade { from, to, start };
            }
        }
        Ok(())
    }

    /// Tờ và phần dưới `point` (tờ trên cùng trước), `None` where the sheets let the mouse through.
    pub fn hit(&self, point: Point) -> Option<(String, Part)> {
        let card = &self.cards[self.front(point)?];
        card.hit(point).map(|part| (card.id.clone(), part))
    }

    /// Where each sheet is, its height and how it is seen. No words of it.
    #[cfg(debug_assertions)]
    pub fn debug(&self) -> serde_json::Value {
        let sheets = self.cards.iter();
        let sheets =
            sheets.map(|card| serde_json::json!([card.at.x, card.at.y, card.height, format!("{:?}", card.show)]));
        sheets.collect()
    }

    pub fn link(&self, id: &str, row: usize, link: usize) -> Option<&str> {
        Some(
            &self
                .cards
                .iter()
                .find(|card| card.id == id)?
                .rows
                .get(row)?
                .links
                .get(link)?
                .url,
        )
    }

    /// Đổi phần đang sáng; `true` nếu có đổi.
    pub fn set_hot(&mut self, hot: Option<(String, Part)>) -> bool {
        let mut changed = hot != self.hot;
        // Chuột rời nút "Xoá?": thôi hỏi, về lại thùng rác.
        for card in self.cards.iter_mut().filter(|card| card.confirm_delete) {
            if hot
                .as_ref()
                .is_none_or(|(id, part)| *id != card.id || *part != Part::Delete)
            {
                card.confirm_delete = false;
                changed = true;
            }
        }
        self.hot = hot;
        changed
    }

    /// Góc trên trái của tờ `id`.
    pub fn at(&self, id: &str) -> Option<Point> {
        self.cards.iter().find(|c| c.id == id).map(|c| c.at)
    }

    /// Đưa tờ `id` lên trên các tờ khác.
    pub fn raise(&mut self, id: &str) -> Result<()> {
        let Some(i) = self.cards.iter().position(|c| c.id == id) else {
            return Ok(());
        };
        let card = self.cards.remove(i);
        self.group.raise_layer(&card.layer)?;
        self.cards.push(card);
        Ok(())
    }

    /// Dời tờ `id` tới `at` (đang kéo); chưa lưu.
    pub fn move_to(&mut self, id: &str, at: Point, bounds: &Bounds) {
        if let Some(card) = self.cards.iter_mut().find(|c| c.id == id) {
            card.at = clamp(at, card.height, bounds);
        }
    }

    /// Lưu chỗ đặt của tờ `id` (thả chuột sau khi kéo).
    pub fn remember(&mut self, id: &str) {
        if self.at(id).is_some() {
            self.save_places();
        }
    }

    /// Ghi chỗ đặt của các tờ đang dán ra `stickies.json` (tờ đã gỡ xuống thì bỏ).
    fn save_places(&mut self) {
        self.places = self
            .cards
            .iter()
            .filter(|c| c.placed)
            .map(|c| (c.id.clone(), Place::new(c.at, c.through)))
            .collect();
        let path = self.data_dir.join("stickies.json");
        let result = serde_json::to_vec(&self.places)
            .map_err(|e| tinyworld_backend::error::AppError::internal(e.to_string()))
            .and_then(|bytes| tinyworld_backend::storage::write_atomic(&path, &bytes));
        if let Err(e) = result {
            log!("Không lưu được stickies.json: {e}");
        }
    }
}

/// Chỗ cho tờ cao `height` không đè lên tờ nào trong `taken` (góc trên trái, chiều cao): theo cột từ mép phải, dò từ
/// trên xuống. Hết chỗ thì xếp lệch theo thứ tự `index` từ góc trên phải.
fn free_spot(taken: &[(Point, f64)], height: f64, bounds: &Bounds, index: usize) -> Point {
    let overlaps = |x: f64, y: f64| {
        taken.iter().any(|(at, h)| {
            x < at.x + WIDTH + SPACING
                && at.x < x + WIDTH + SPACING
                && y < at.y + h + SPACING
                && at.y < y + height + SPACING
        })
    };
    let mut x = bounds.right - MARGIN - WIDTH;
    while x >= bounds.left + MARGIN {
        let mut y = bounds.top + MARGIN;
        while y + height + SHADOW <= bounds.floor - MARGIN {
            if !overlaps(x, y) {
                return Point { x, y };
            }
            y += STEP;
        }
        x -= WIDTH + SPACING;
    }
    let shift = (index % 10) as f64 * CASCADE;
    Point {
        x: bounds.right - MARGIN - WIDTH - shift,
        y: bounds.top + MARGIN + shift,
    }
}

/// Giữ tờ giấy cao `height` nằm trọn trong `bounds`.
fn clamp(at: Point, height: f64, bounds: &Bounds) -> Point {
    let x = at.x.min(bounds.right - WIDTH).max(bounds.left);
    let y = at.y.min(bounds.floor - height - SHADOW).max(bounds.top);
    Point { x, y }
}

impl Card {
    fn content_x() -> f64 {
        BORDER + PAD
    }

    fn content_width() -> f64 {
        WIDTH - 2.0 * (BORDER + PAD)
    }

    /// Dàn chữ cho `px` pixel màn hình mỗi CSS pixel, tính chiều cao tờ giấy.
    fn build(&mut self, gfx: &Gfx, px: f64, images: &mut Images) -> Result<()> {
        let k = px as f32;
        let body = gfx.text_format(FONT * k, 400, LINE * k)?;
        let bold = gfx.text_format(FONT * k, 650, LINE * k)?;
        let head = gfx.text_format(TITLE_FONT * k, 700, TITLE_FONT * 1.35 * k)?;
        let small = gfx.text_format(11.0 * k, 650, 11.0 * 1.3 * k)?;
        let label = tinyworld_backend::i18n::t("notes.deleteShort");
        let (layout, width, _) = gfx.layout(&label, &small, (WIDTH * px) as f32)?;
        self.delete_label = Some((layout, f64::from(width) / px));
        // Tiêu đề một dòng, dài quá thì "…".
        let buttons = self.buttons_width();
        let title_width = Self::content_width() - buttons;
        self.title = if self.look.title.is_empty() {
            None
        } else {
            let (layout, _, _) = gfx.layout(&self.look.title, &head, (title_width * px) as f32)?;
            // SAFETY: `trimming` is copied, and the layout keeps its own reference to the sign.
            unsafe {
                layout.SetWordWrapping(windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let sign = gfx.ellipsis(&head)?;
                layout.SetTrimming(&trimming, &sign)?;
            }
            Some(layout)
        };
        // Không có tiêu đề: chữ bắt đầu ngay hàng đầu, chừa chỗ cho các nút bên phải.
        let header_y = BORDER + STRIP + 4.0;
        let top = if self.title.is_some() {
            header_y + HEADER
        } else {
            header_y + 1.0
        };
        let beside_buttons = |y: f64| if y < header_y + HEADER { buttons } else { 0.0 };
        let mut y = top;
        let mut rows = Vec::new();
        let lines = lines_of(&self.look.text);
        self.images = lines
            .iter()
            .filter_map(|line| match line {
                Line::Image(reference) => Some(reference.clone()),
                _ => None,
            })
            .collect();
        // Dàn hết chữ; tờ giấy cao tối đa MAX_HEIGHT, phần dưới xem bằng cách lăn chuột (`scroll`).
        for line in &lines {
            if let Line::Table(table) = line {
                // Bảng không lách cạnh các nút trên cùng: các hàng phải cùng bề ngang.
                y = y.max(header_y + HEADER);
                for (index, cells) in table.iter().enumerate() {
                    let row = Self::table_row(gfx, cells, index == 0, index + 1 == table.len(), y, px, (&body, &bold))?;
                    y += row.height;
                    rows.push(row);
                }
                continue;
            }
            let row = match line {
                Line::Table(_) => unreachable!("bảng đã dàn ở trên"),
                Line::Gap => Row {
                    y,
                    height: GAP,
                    ..Row::default()
                },
                Line::Text {
                    text,
                    bold: strong,
                    muted,
                    indent,
                } => {
                    let x = Self::content_x() + f64::from(*indent) * INDENT;
                    let width = Self::content_width() - f64::from(*indent) * INDENT - beside_buttons(y);
                    let format = if *strong { &bold } else { &body };
                    Row {
                        muted: *muted,
                        ..Row::text(gfx, text, format, x, y, width, px)?
                    }
                }
                Line::Check { text, done, source } => {
                    let x = Self::content_x() + BOX + BOX_GAP;
                    let width = Self::content_width() - BOX - BOX_GAP - beside_buttons(y);
                    let row = Row::text(gfx, text, &body, x, y, width, px)?;
                    if let Some(layout) = row.layout.as_ref().filter(|_| *done) {
                        // SAFETY: takes plain values; the range covers the text.
                        unsafe {
                            layout.SetStrikethrough(
                                true,
                                DWRITE_TEXT_RANGE {
                                    startPosition: 0,
                                    length: text.value.encode_utf16().count() as u32,
                                },
                            )?;
                        }
                    }
                    Row {
                        muted: *done,
                        check: Some((*source, *done)),
                        ..row
                    }
                }
                Line::Image(reference) => {
                    let x = Self::content_x();
                    let width = Self::content_width() - beside_buttons(y);
                    match images.get(reference) {
                        ImageSlot::Ready(image) => {
                            // Ảnh đã thu nhỏ sẵn (luồng nền) nên thu tiếp theo cỡ màn hình này rất nhanh.
                            let (w, h) = fit_image(image.width(), image.height(), width, px);
                            let thumb = image::imageops::thumbnail(image, w, h);
                            let bitmap = gfx.bitmap(w, h, &crate::sprites::premultiplied_bgra(thumb))?;
                            let size = (f64::from(w) / px, f64::from(h) / px);
                            Row {
                                x,
                                y,
                                height: size.1 + GAP,
                                image: Some((bitmap, size.0, size.1)),
                                ..Row::default()
                            }
                        }
                        // Đang giải mã: chừa đúng chỗ của ảnh (theo cỡ ảnh gốc), ảnh hiện ra thì không xô tờ.
                        ImageSlot::Loading(Some((iw, ih))) => {
                            let (_, h) = fit_image(*iw, *ih, width, px);
                            Row {
                                x,
                                y,
                                height: f64::from(h) / px + GAP,
                                ..Row::default()
                            }
                        }
                        // Không đọc được: chữ "Ảnh ghi chú".
                        _ => {
                            let label = tinyworld_backend::i18n::t("notes.format.image");
                            Row {
                                muted: true,
                                ..Row::text(gfx, &Inline::text(&label), &body, x, y, width, px)?
                            }
                        }
                    }
                }
            };
            y += row.height;
            rows.push(row);
        }
        self.height = (y + PAD + BORDER - 2.0).min(MAX_HEIGHT).max(top + PAD + BORDER).ceil();
        self.top = top;
        self.content = y;
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
        self.rows = rows;
        self.built = Some(px);
        Ok(())
    }

    /// Phần chữ nhìn thấy (từ trên xuống, CSS pixel của tờ giấy). Đã cuộn thì chữ không chui lên cạnh các nút trên cùng.
    fn view(&self) -> (f64, f64) {
        let top = if self.scroll > 0.0 {
            self.top.max(BORDER + STRIP + 4.0 + HEADER)
        } else {
            self.top
        };
        (top, self.height - BORDER - PAD + 2.0)
    }

    /// Cuộn xa nhất: đáy chữ chạm đáy phần nhìn thấy.
    fn max_scroll(&self) -> f64 {
        (self.content - (self.height - BORDER - PAD + 2.0)).max(0.0)
    }

    /// Thanh cuộn mép phải (x, y, rộng, cao) khi chữ dài hơn tờ giấy.
    fn scrollbar(&self) -> Option<(f64, f64, f64, f64)> {
        let max = self.max_scroll();
        if max <= 0.0 {
            return None;
        }
        let (top, bottom) = (self.top, self.view().1);
        let track = bottom - top;
        let thumb = (track * track / (track + max)).max(SCROLLBAR_MIN).min(track);
        let y = top + (track - thumb) * self.scroll / max;
        Some((WIDTH - BORDER - SCROLLBAR - 2.0, y, SCROLLBAR, thumb))
    }

    fn close_rect(&self) -> (f64, f64, f64, f64) {
        (
            WIDTH - BORDER - PAD - CLOSE + 4.0,
            BORDER + STRIP + 4.0 + (HEADER - CLOSE) / 2.0,
            CLOSE,
            CLOSE,
        )
    }

    /// Một hàng bảng ở `y`: các cột chia đều bề ngang tờ giấy, chữ trong ô tự xuống dòng; hàng tiêu đề chữ đậm.
    fn table_row(
        gfx: &Gfx,
        cells: &[Inline],
        header: bool,
        last: bool,
        y: f64,
        px: f64,
        (body, bold): (&IDWriteTextFormat, &IDWriteTextFormat),
    ) -> Result<Row> {
        let left = Self::content_x();
        let width = Self::content_width();
        let column = width / cells.len().max(1) as f64;
        let format = if header { bold } else { body };
        // Bảng nhiều cột (có từ trước giới hạn): ô hẹp thì lề trong nhỏ lại cho chữ có chỗ.
        let pad = if column < 44.0 { CELL_PAD_X / 2.0 } else { CELL_PAD_X };
        let mut height: f64 = 0.0;
        let mut layouts = Vec::with_capacity(cells.len());
        for (i, cell) in cells.iter().enumerate() {
            let (layout, _, h) = gfx.layout(&cell.value, format, ((column - 2.0 * pad) * px).max(1.0) as f32)?;
            cell.apply_styles(&layout)?;
            let h = if cell.styles.is_empty() {
                h
            } else {
                measured_height(&layout)?
            };
            height = height.max(f64::from(h) / px);
            layouts.push((left + i as f64 * column + pad, layout));
        }
        let splits = (1..cells.len()).map(|i| left + i as f64 * column).collect();
        Ok(Row {
            y,
            height: height.max(f64::from(LINE)) + 2.0 * CELL_PAD_Y,
            cells: layouts,
            table: Some(TableEdge {
                left,
                width,
                splits,
                header,
                last,
            }),
            ..Row::default()
        })
    }

    /// Beside the ×, at the same place on every sheet.
    fn eye_rect(&self) -> (f64, f64, f64, f64) {
        let (x, y, width, height) = self.close_rect();
        (x - width - BUTTON_GAP, y, width, height)
    }

    /// The bin beside the eye. It grows to the left with the words while it asks "Xoá?".
    fn delete_rect(&self) -> (f64, f64, f64, f64) {
        let (x, y, width, height) = self.eye_rect();
        let wide = self
            .delete_label
            .as_ref()
            .filter(|_| self.confirm_delete)
            .map(|(_, label)| label + 12.0);
        let width = wide.unwrap_or(width);
        (x - width - BUTTON_GAP, y, width, height)
    }

    /// A task goes away on the server, not here.
    fn can_delete(&self) -> bool {
        work_of(&self.id).is_none()
    }

    fn buttons_width(&self) -> f64 {
        let buttons = if self.can_delete() { 3.0 } else { 2.0 };
        buttons * (CLOSE + BUTTON_GAP) - BUTTON_GAP + 4.0
    }

    /// Whether it takes the mouse at `point`, which is on it.
    fn solid(&self, point: Point) -> bool {
        !self.through || self.on_button(self.eye_rect(), point)
    }

    /// A little around a button counts too.
    fn on_button(&self, (left, top, width, height): (f64, f64, f64, f64), point: Point) -> bool {
        let (x, y) = (point.x - self.at.x - left, point.y - self.at.y - top);
        (-3.0..=width + 3.0).contains(&x) && (-3.0..=height + 3.0).contains(&y)
    }

    fn contains(&self, point: Point) -> bool {
        let (x, y) = (point.x - self.at.x, point.y - self.at.y);
        (0.0..=WIDTH).contains(&x) && (0.0..=self.height).contains(&y)
    }

    fn hit(&self, point: Point) -> Option<Part> {
        if !self.contains(point) {
            return None;
        }
        let (x, y) = (point.x - self.at.x, point.y - self.at.y);
        let buttons = [
            (self.close_rect(), Part::Close),
            (self.eye_rect(), Part::Eye),
            (self.delete_rect(), Part::Delete),
        ];
        for (button, part) in buttons {
            if part == Part::Delete && !self.can_delete() {
                continue;
            }
            if self.on_button(button, point) {
                return Some(part);
            }
        }
        // Ngoài phần chữ nhìn thấy (bị cuộn khuất): chỉ là thân tờ giấy.
        let (view_top, view_bottom) = self.view();
        if y < view_top || y >= view_bottom {
            return Some(Part::Body);
        }
        // Toạ độ trong chữ đã cuộn.
        let y = y + self.scroll;
        for (index, row) in self.rows.iter().enumerate() {
            if y < row.y || y >= row.y + row.height {
                continue;
            }
            if let Some(layout) = row.layout.as_ref().filter(|_| !row.links.is_empty()) {
                let px = self.built.unwrap_or(1.0);
                let mut trailing = BOOL::default();
                let mut inside = BOOL::default();
                let mut metrics = DWRITE_HIT_TEST_METRICS::default();
                // SAFETY: the three variables have room for the answers.
                let result = unsafe {
                    layout.HitTestPoint(
                        ((x - row.x) * px) as f32,
                        ((y - row.y) * px) as f32,
                        &mut trailing,
                        &mut inside,
                        &mut metrics,
                    )
                };
                if result.is_ok()
                    && inside.as_bool()
                    && let Some(link) = row
                        .links
                        .iter()
                        .position(|link| (link.start..link.end).contains(&metrics.textPosition))
                {
                    return Some(Part::Link(index, link));
                }
            }
            if let Some((source, _)) = row.check.filter(|_| (BORDER..=WIDTH - BORDER).contains(&x)) {
                return Some(Part::Check(source));
            }
        }
        Some(Part::Body)
    }

    fn draw(&self, hot: Option<Part>, px: f64) -> Result<()> {
        let k = px as f32;
        let s = |v: f64| (v * px) as f32;
        let (w, h) = (WIDTH, self.height);
        let (r, g, b) = (
            (self.look.color >> 16) as u8,
            (self.look.color >> 8) as u8,
            self.look.color as u8,
        );
        self.layer.draw(|canvas| {
            let ink = canvas.brush(INK)?;
            let paper = canvas.brush(PAPER)?;
            let muted = canvas.brush(MUTED)?;
            let light = canvas.brush(HOT)?;
            let done = canvas.brush(DONE)?;
            let link = canvas.brush(LINK)?;
            let link_hot = canvas.brush(LINK_HOT)?;
            let strip = canvas.brush(Color::rgba(r, g, b, 1.0))?;
            let shadow = canvas.brush(Color::rgba(42, 35, 64, 0.3))?;
            let rounded = |x: f64, y: f64, w: f64, h: f64, radius: f64| D2D1_ROUNDED_RECT {
                rect: rect(s(x), s(y), s(w), s(h)),
                radiusX: s(radius),
                radiusY: s(radius),
            };
            canvas.fill_rounded(&rounded(0.0, SHADOW, w, h, RADIUS), &shadow);
            canvas.fill_rounded(&rounded(0.0, 0.0, w, h, RADIUS), &ink);
            canvas.fill_rounded(
                &rounded(BORDER, BORDER, w - 2.0 * BORDER, h - 2.0 * BORDER, RADIUS - BORDER),
                &paper,
            );
            // Dải màu nhóm: bo theo góc trên, phần dưới vuông.
            canvas.push_clip(s(BORDER), s(BORDER), s(w - 2.0 * BORDER), s(STRIP));
            canvas.fill_rounded(
                &rounded(BORDER, BORDER, w - 2.0 * BORDER, STRIP * 3.0, RADIUS - BORDER),
                &strip,
            );
            canvas.pop_clip();
            let header_y = BORDER + STRIP + 4.0;
            if let Some(title) = &self.title {
                canvas.text(title, s(Self::content_x()), s(header_y + 1.0), &ink);
            }
            // Nút ×: vòng tròn sáng lên khi con trỏ nằm trên.
            let (cx, cy, cw, _) = self.close_rect();
            let (mx, my, radius) = (cx + cw / 2.0, cy + cw / 2.0, cw / 2.0);
            if hot == Some(Part::Close) {
                canvas.fill_circle(s(mx), s(my), s(radius), &light);
            }
            let arm = radius * 0.42;
            canvas.line((s(mx - arm), s(my - arm)), (s(mx + arm), s(my + arm)), &ink, 1.6 * k);
            canvas.line((s(mx + arm), s(my - arm)), (s(mx - arm), s(my + arm)), &ink, 1.6 * k);
            let (ex, ey, ew, _) = self.eye_rect();
            if hot == Some(Part::Eye) {
                canvas.fill_circle(s(ex + ew / 2.0), s(ey + ew / 2.0), s(ew / 2.0), &light);
            }
            canvas.svg(if self.through { EYE_OFF } else { EYE }, s(ex), s(ey), s(ew))?;
            let (tx, ty, tw, th) = self.delete_rect();
            if let Some((label, label_width)) = self.delete_label.as_ref().filter(|_| self.confirm_delete) {
                // Đã bấm thùng rác một lần: nút đỏ "Xoá?", bấm lần nữa là xoá.
                let red = canvas.brush(TRASH_CONFIRM)?;
                canvas.fill_rounded(&rounded(tx, ty, tw, th, th / 2.0), &red);
                let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
                // SAFETY: `metrics` has room for the answer.
                unsafe { label.GetMetrics(&mut metrics)? };
                let text_y = ty + (th - f64::from(metrics.height) / px) / 2.0;
                canvas.text(label, s(tx + (tw - label_width) / 2.0), s(text_y), &paper);
            } else if self.can_delete() {
                if hot == Some(Part::Delete) {
                    let trash_hot = canvas.brush(TRASH_HOT)?;
                    canvas.fill_circle(s(tx + tw / 2.0), s(ty + tw / 2.0), s(tw / 2.0), &trash_hot);
                }
                let stroke = |(ax, ay): (f64, f64), (bx, by): (f64, f64)| {
                    canvas.line((s(tx + ax), s(ty + ay)), (s(tx + bx), s(ty + by)), &ink, 1.25 * k);
                };
                stroke((3.0, 5.0), (13.0, 5.0));
                stroke((6.0, 3.0), (10.0, 3.0));
                stroke((4.8, 5.0), (5.4, 13.0));
                stroke((5.4, 13.0), (10.6, 13.0));
                stroke((10.6, 13.0), (11.2, 5.0));
                stroke((7.9, 7.4), (7.9, 10.7));
            }
            // Chữ: chỉ trong phần nhìn thấy, dịch lên theo chỗ cuộn.
            let (view_top, view_bottom) = self.view();
            canvas.push_clip(s(BORDER), s(view_top), s(w - 2.0 * BORDER), s(view_bottom - view_top));
            canvas.transform(&windows_numerics::Matrix3x2::translation(0.0, -s(self.scroll)));
            for (index, row) in self.rows.iter().enumerate() {
                if row.y + row.height < self.scroll + view_top || row.y > self.scroll + view_bottom {
                    continue;
                }
                if let Some(edge) = &row.table {
                    let (bottom, right) = (row.y + row.height, edge.left + edge.width);
                    if edge.header {
                        let head = canvas.brush(TABLE_HEAD)?;
                        canvas.fill_rect(s(edge.left), s(row.y), s(edge.width), s(row.height), &head);
                    }
                    let line = |a: (f64, f64), b: (f64, f64), width: f32| {
                        canvas.line((s(a.0), s(a.1)), (s(b.0), s(b.1)), &muted, width)
                    };
                    line(
                        (edge.left, row.y),
                        (right, row.y),
                        if edge.header { 1.2 * k } else { 0.8 * k },
                    );
                    if edge.last {
                        line((edge.left, bottom), (right, bottom), 1.2 * k);
                    }
                    for x in std::iter::once(edge.left)
                        .chain(edge.splits.iter().copied())
                        .chain(std::iter::once(right))
                    {
                        line((x, row.y), (x, bottom), 0.8 * k);
                    }
                    for (x, layout) in &row.cells {
                        canvas.color_text(layout, s(*x), s(row.y + CELL_PAD_Y), &ink);
                    }
                    continue;
                }
                if let Some((bitmap, width, height)) = &row.image {
                    let to = rect(s(row.x), s(row.y), s(*width), s(*height));
                    canvas.image(bitmap, &to, D2D1_INTERPOLATION_MODE_LINEAR);
                }
                let Some(layout) = &row.layout else { continue };
                if let Some((source, checked)) = row.check {
                    if hot == Some(Part::Check(source)) {
                        let lit = rounded(BORDER + 3.0, row.y - 1.0, w - 2.0 * BORDER - 6.0, row.height + 2.0, 4.0);
                        canvas.fill_rounded(&lit, &light);
                    }
                    let (bx, by) = (Self::content_x(), row.y + (f64::from(LINE) - BOX) / 2.0);
                    let frame = rounded(bx, by, BOX, BOX, 3.0);
                    if checked {
                        canvas.fill_rounded(&frame, &done);
                    } else {
                        canvas.fill_rounded(&frame, &paper);
                    }
                    canvas.stroke_rounded(&frame, &ink, 1.4 * k);
                    if checked {
                        canvas.line((s(bx + 2.8), s(by + 6.2)), (s(bx + 5.0), s(by + 8.6)), &paper, 1.8 * k);
                        canvas.line((s(bx + 5.0), s(by + 8.6)), (s(bx + 9.4), s(by + 3.4)), &paper, 1.8 * k);
                    }
                }
                let brush = if row.muted { &muted } else { &ink };
                for (i, span) in row.links.iter().enumerate() {
                    let effect = if hot == Some(Part::Link(index, i)) {
                        &link_hot
                    } else {
                        &link
                    };
                    // SAFETY: the effect is a brush, which is what Direct2D takes it for, and the layout keeps its own
                    // reference to it.
                    unsafe { layout.SetDrawingEffect(effect, span.range())? };
                }
                canvas.color_text(layout, s(row.x), s(row.y), brush);
            }
            canvas.reset();
            canvas.pop_clip();
            // Thanh cuộn: chữ dài hơn tờ giấy, lăn chuột để xem tiếp.
            if let Some((x, y, width, height)) = self.scrollbar() {
                let thumb = canvas.brush(Color::rgba(42, 35, 64, 0.35))?;
                canvas.fill_rounded(&rounded(x, y, width, height, width / 2.0), &thumb);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn text(t: &str) -> Line {
        Line::Text {
            text: Inline::text(t),
            bold: false,
            muted: false,
            indent: 0,
        }
    }

    fn styled(t: &str, spans: &[(u32, u32, Style)]) -> Inline {
        Inline {
            styles: spans
                .iter()
                .map(|&(start, end, style)| Span { start, end, style })
                .collect(),
            ..Inline::text(t)
        }
    }

    #[test]
    fn kieu_chu_dam_nghieng_gach_code() {
        let parsed = Inline::parse("• ", "**đậm** *nghiêng* ~~gạch~~ `x` và ***cả hai***");
        assert_eq!(parsed.value, "• đậm nghiêng gạch x và cả hai");
        // Vị trí theo UTF-16, tính cả "• " phía trước.
        assert_eq!(
            parsed.styles,
            styled(
                "",
                &[
                    (2, 5, Style::Bold),
                    (6, 13, Style::Italic),
                    (14, 18, Style::Strike),
                    (19, 20, Style::Code),
                    (24, 30, Style::Bold),
                    (24, 30, Style::Italic),
                ]
            )
            .styles
        );
        // Dấu chưa đóng thì không có kiểu nào.
        assert!(Inline::parse("", "**chưa đóng").styles.is_empty());
    }

    #[test]
    fn markdown_thanh_dong_cua_to_giay() {
        let md = "# Đi chợ\n\n- [ ] **sữa** tươi\n- [x] trứng\n\n\n- rau\n  - cải\n1. một\n> nhớ mang túi\n---\n[link](https://a.b) và `code`\n";
        assert_eq!(
            lines_of(md),
            vec![
                Line::Text {
                    text: Inline::text("Đi chợ"),
                    bold: true,
                    muted: false,
                    indent: 0
                },
                Line::Gap,
                Line::Check {
                    text: styled("sữa tươi", &[(0, 3, Style::Bold)]),
                    done: false,
                    source: 2
                },
                Line::Check {
                    text: Inline::text("trứng"),
                    done: true,
                    source: 3
                },
                Line::Gap,
                text("• rau"),
                Line::Text {
                    text: Inline::text("• cải"),
                    bold: false,
                    muted: false,
                    indent: 1
                },
                text("1. một"),
                Line::Text {
                    text: Inline::text("nhớ mang túi"),
                    bold: false,
                    muted: true,
                    indent: 0
                },
                Line::Gap,
                Line::Text {
                    text: Inline {
                        value: "link và code".into(),
                        links: vec![Link {
                            start: 0,
                            end: 4,
                            url: "https://a.b".into()
                        }],
                        images: vec![],
                        styles: vec![Span {
                            start: 8,
                            end: 12,
                            style: Style::Code
                        }],
                    },
                    bold: false,
                    muted: false,
                    indent: 0,
                },
            ]
        );
    }

    #[test]
    fn giu_dau_khong_phai_markdown() {
        assert_eq!(Inline::parse("", "5 * 3 = 15").value, "5 * 3 = 15");
        assert_eq!(Inline::parse("", "a\\*b").value, "a*b");
        assert_eq!(Inline::parse("", "~~bỏ~~ _nghiêng_").value, "bỏ nghiêng");
        assert_eq!(Inline::parse("", "[chưa đóng").value, "[chưa đóng");
    }

    #[test]
    fn khoang_trang_anh_va_lien_ket_trong_o_tich() {
        let reference = format!("notes-images/{}.png", "a".repeat(64));
        let markdown = format!("&nbsp;\n- [x] 🐟 [190446](https://a.b/t(1))\n&nbsp;\n![ảnh]({reference})\n&nbsp;");
        assert_eq!(
            lines_of(&markdown),
            vec![
                Line::Check {
                    text: Inline {
                        value: "🐟 190446".into(),
                        links: vec![Link {
                            start: 3,
                            end: 9,
                            url: "https://a.b/t(1)".into()
                        }],
                        images: vec![],
                        styles: vec![],
                    },
                    done: true,
                    source: 1,
                },
                Line::Gap,
                Line::Image(reference),
            ]
        );
    }

    #[test]
    #[ignore = "cần DirectComposition trên phiên Windows"]
    fn ve_anh_va_bam_link_tren_to_dan() -> Result<()> {
        use tinyworld_backend::notes::NotesStore;
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP};
        use windows::core::{PCWSTR, w};

        // SAFETY: a hidden window of a class that comes with Windows; there is no name.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                640,
                480,
                None,
                None,
                None,
                None,
            )?
        };
        let dir = std::env::temp_dir().join(format!("tinyworld-sticky-draw-{}", std::process::id()));
        let result = (|| -> Result<()> {
            let gfx = Gfx::new(hwnd)?;
            let (sent, loaded) = std::sync::mpsc::channel();
            let ready: ImageReady = Arc::new(move |reference, image| {
                let _ = sent.send((reference, image));
            });
            let mut stickies = Stickies::new(&gfx, &dir, ready)?;
            let store = NotesStore::load(&dir);
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(80, 40, image::Rgba([35, 91, 179, 255]))
                .write_to(&mut png, image::ImageFormat::Png)?;
            let reference = store.store_image(&png.into_inner())?;
            let note = store.add("Task Priority", None)?.unwrap();
            let state = store
                .patch(&note.id, |note| {
                    note.sticky = true;
                    note.text = format!("- [x] [190446](https://example.test/190446)\n&nbsp;\n![ảnh]({reference})");
                })?
                .unwrap();
            let bounds = Bounds {
                left: 0.0,
                right: 640.0,
                top: 0.0,
                floor: 480.0,
            };
            stickies.sync(&gfx, &state, &bounds)?;
            stickies.place(&gfx, &bounds, 1.0)?;
            // Ảnh đọc ở luồng nền: lúc đầu chỉ có chữ, đọc xong thì dàn lại có ảnh.
            assert!(stickies.cards[0].rows.iter().all(|row| row.image.is_none()));
            let waiting = stickies.cards[0].height;
            let (reference, image) = loaded.recv_timeout(std::time::Duration::from_secs(5))?;
            assert!(stickies.image_loaded(reference, image));
            stickies.place(&gfx, &bounds, 1.0)?;
            // Đã chừa chỗ cho ảnh từ trước: ảnh hiện ra không làm tờ cao lên đè tờ khác.
            assert_eq!(stickies.cards[0].height, waiting);
            gfx.commit()?;
            let card = &stickies.cards[0];
            let row = &card.rows[0];
            assert!(card.rows.iter().any(|row| row.image.is_some()));
            let buttons = [
                (card.delete_rect(), Part::Delete),
                (card.eye_rect(), Part::Eye),
                (card.close_rect(), Part::Close),
            ];
            for ((x, y, width, height), part) in buttons {
                let point = Point {
                    x: card.at.x + x + width / 2.0,
                    y: card.at.y + y + height / 2.0,
                };
                assert_eq!(stickies.hit(point), Some((note.id.clone(), part)));
            }
            let link = Point {
                x: card.at.x + row.x + 2.0,
                y: card.at.y + row.y + 4.0,
            };
            assert_eq!(stickies.hit(link), Some((note.id.clone(), Part::Link(0, 0))));
            let checkbox = Point {
                x: card.at.x + Card::content_x() + 2.0,
                y: link.y,
            };
            assert_eq!(stickies.hit(checkbox), Some((note.id.clone(), Part::Check(0))));

            // Thùng rác: bấm lần đầu chỉ hỏi "Xoá?" (nút rộng ra), lần hai mới xoá; chuột rời nút thì thôi hỏi.
            let (x, y, width, _) = stickies.cards[0].delete_rect();
            assert!(!stickies.confirm_delete(&note.id));
            assert!(stickies.cards[0].delete_rect().2 > width);
            stickies.set_hot(Some((note.id.clone(), Part::Delete)));
            assert!(stickies.confirm_delete(&note.id));
            stickies.set_hot(Some((note.id.clone(), Part::Body)));
            assert_eq!(
                stickies.cards[0].delete_rect(),
                (x, y, width, stickies.cards[0].delete_rect().3)
            );
            assert!(!stickies.confirm_delete(&note.id));
            stickies.place(&gfx, &bounds, 1.0)?;

            // Chữ dài: tờ cao tối đa MAX_HEIGHT, có thanh cuộn, lăn chuột thì cuộn, ô tích bấm theo chỗ đã cuộn.
            let long = store.add("Dài", None)?.unwrap();
            let text: Vec<String> = (0..40).map(|i| format!("- [ ] việc {i}")).collect();
            let state = store
                .patch(&long.id, |note| {
                    note.sticky = true;
                    note.text = text.join("\n");
                })?
                .unwrap();
            stickies.sync(&gfx, &state, &bounds)?;
            stickies.place(&gfx, &bounds, 1.0)?;
            let card = stickies.cards.iter().find(|card| card.id == long.id).unwrap();
            assert_eq!(card.height, MAX_HEIGHT);
            assert!(card.max_scroll() > 0.0 && card.scrollbar().is_some());
            let (at, first) = (card.at, card.rows[0].y);
            let inside = Point {
                x: at.x + Card::content_x() + 2.0,
                y: at.y + first + 4.0,
            };
            assert_eq!(stickies.hit(inside), Some((long.id.clone(), Part::Check(0))));
            assert!(!stickies.scroll(inside, 120.0), "đang ở đầu, lăn lên không cuộn");
            assert!(stickies.scroll(inside, -120.0));
            let card = stickies.cards.iter().find(|card| card.id == long.id).unwrap();
            assert_eq!(card.scroll, SCROLL_STEP);
            let shown = card
                .rows
                .iter()
                .position(|row| row.y >= card.scroll + card.view().0)
                .unwrap();
            let point = Point {
                x: inside.x,
                y: at.y + card.rows[shown].y - card.scroll + 4.0,
            };
            assert_eq!(stickies.hit(point), Some((long.id.clone(), Part::Check(shown))));
            for _ in 0..100 {
                stickies.scroll(inside, -120.0);
            }
            let card = stickies.cards.iter().find(|card| card.id == long.id).unwrap();
            assert_eq!(card.scroll, card.max_scroll());
            assert!(!stickies.scroll(inside, -120.0), "đã tới đáy");
            stickies.place(&gfx, &bounds, 1.0)?;
            gfx.commit()?;
            Ok(())
        })();
        // SAFETY: this thread made the window, and it is not used again.
        unsafe { DestroyWindow(hwnd)? };
        let _ = std::fs::remove_dir_all(dir);
        result
    }

    #[test]
    fn the_eye_keeps_a_sheet_out_of_the_way() -> Result<()> {
        use tinyworld_backend::notes::Note;
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP};
        use windows::core::{PCWSTR, w};
        // SAFETY: a hidden window of a class that comes with Windows; there is no name.
        let hwnd = unsafe {
            let (class, name) = (w!("STATIC"), PCWSTR::null());
            let style = WINDOW_EX_STYLE::default();
            CreateWindowExW(style, class, name, WS_POPUP, 0, 0, 640, 480, None, None, None, None)?
        };
        let gfx = Gfx::new(hwnd)?;
        let dir = std::env::temp_dir().join(format!("tinyworld-sticky-through-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let mut stickies = Stickies::new(&gfx, &dir, Arc::new(|_, _| {}))?;
        let note = |id: &str| Note {
            id: id.into(),
            group: None,
            title: "Title".into(),
            text: "- [ ] one\n- [ ] two\n- [ ] three".into(),
            pinned: false,
            sticky: true,
            created: 0,
            updated: 0,
        };
        let state = NotesState {
            notes: vec![note("a"), note("b")],
            ..NotesState::default()
        };
        let bounds = Bounds {
            left: 0.0,
            right: 640.0,
            top: 0.0,
            floor: 480.0,
        };
        stickies.sync(&gfx, &state, &bounds)?;
        stickies.place(&gfx, &bounds, 1.0)?;
        let at = |stickies: &Stickies, y: f64| {
            let at = stickies.at("a").unwrap();
            Point {
                x: at.x + Card::content_x() + 2.0,
                y: at.y + y,
            }
        };
        let (head, body) = (at(&stickies, 12.0), at(&stickies, BORDER + STRIP + HEADER + 10.0));
        let (x, y, ..) = stickies.cards[0].eye_rect();
        let eye = Point {
            x: stickies.cards[0].at.x + x + 8.0,
            y: stickies.cards[0].at.y + y + 8.0,
        };
        let shows = |stickies: &Stickies| [stickies.cards[0].show, stickies.cards[1].show];

        // A sheet stays as it is until its eye is pressed.
        assert!(!stickies.follow(Some(body)));
        assert_eq!(stickies.hit(body), Some(("a".into(), Part::Check(0))));

        // Then nothing of it is in the way but the eye itself. The other sheet does not change.
        stickies.toggle_through("a");
        assert!(stickies.follow(Some(body)));
        assert!(!stickies.follow(Some(body)), "nothing to draw");
        assert_eq!(shows(&stickies), [Show::Aside, Show::Full]);
        assert!(stickies.hit(body).is_none() && !stickies.scroll(body, -120.0));
        assert!(!stickies.follow(Some(head)), "the title is like the rest");
        assert!(stickies.hit(head).is_none());
        assert!(stickies.follow(Some(eye)));
        assert_eq!(shows(&stickies), [Show::Full; 2]);
        assert_eq!(stickies.hit(eye), Some(("a".into(), Part::Eye)));
        assert!(stickies.follow(Some(body)) && stickies.follow(None));
        assert_eq!(shows(&stickies), [Show::Full; 2]);

        // Another sheet in front of it is used as ever.
        let place = stickies.at("a").unwrap();
        stickies.move_to("b", place, &bounds);
        assert!(!stickies.follow(Some(body)));
        assert_eq!(stickies.hit(body), Some(("b".into(), Part::Check(0))));

        // It is remembered, and a file from before the eye can be read.
        let mut again = Stickies::new(&gfx, &dir, Arc::new(|_, _| {}))?;
        again.sync(&gfx, &state, &bounds)?;
        assert_eq!(again.cards.iter().map(|c| c.through).collect::<Vec<_>>(), [true, false]);
        std::fs::write(dir.join("stickies.json"), r#"{"a":[30.0,40.0],"b":[50.0,60.0,true]}"#)?;
        let mut again = Stickies::new(&gfx, &dir, Arc::new(|_, _| {}))?;
        again.sync(&gfx, &state, &bounds)?;
        assert_eq!(again.at("a"), Some(Point { x: 30.0, y: 40.0 }));
        assert_eq!(again.cards.iter().map(|c| c.through).collect::<Vec<_>>(), [false, true]);

        // Pressed again, the sheet is as solid as it looks.
        stickies.toggle_through("a");
        stickies.raise("a")?;
        assert!(!stickies.follow(Some(body)));
        assert_eq!(stickies.hit(body), Some(("a".into(), Part::Check(0))));
        drop(again);
        drop((stickies, gfx));
        // SAFETY: this thread made the window, and it is not used again.
        unsafe { DestroyWindow(hwnd)? };
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn an_opacity_goes_on_from_where_it_is() {
        let start = Instant::now();
        let fade = Fade {
            from: 0.8,
            to: 0.2,
            start,
        };
        let at = |part: f32| fade.at(start + Duration::from_secs_f32(FADE_SECONDS * part));
        for (part, wanted) in [(0.0, 0.8), (0.5, 0.35), (1.0, 0.2), (9.0, 0.2)] {
            assert!((at(part) - wanted).abs() < 0.001, "{part}");
        }
    }

    #[test]
    fn khoi_code_va_bang() {
        let md = "```\nlet a = **1**;\n```\n| a | b |\n|---|:-:|\n| 1 | 2 |";
        assert_eq!(
            lines_of(md),
            vec![
                Line::Text {
                    text: Inline::text("let a = **1**;"),
                    bold: false,
                    muted: true,
                    indent: 0
                },
                Line::Table(vec![
                    vec![Inline::text("a"), Inline::text("b")],
                    vec![Inline::text("1"), Inline::text("2")],
                ]),
            ]
        );
    }

    #[test]
    fn bang_thanh_bang_ke_ca_bang_nhieu_cot() {
        let md = "Trước\n| Tên | Giá |\n| :--- | ---: |\n| **Sữa** | 30k |\n| Trứng |\nSau";
        assert_eq!(
            lines_of(md),
            vec![
                text("Trước"),
                Line::Table(vec![
                    vec![Inline::text("Tên"), Inline::text("Giá")],
                    // Chữ đậm trong ô bảng vẫn đậm.
                    vec![styled("Sữa", &[(0, 3, Style::Bold)]), Inline::text("30k")],
                    // Thiếu ô thì thêm ô trống cho đủ cột.
                    vec![Inline::text("Trứng"), Inline::default()],
                ]),
                text("Sau"),
            ]
        );
        let wide = "| 1 | 2 | 3 | 4 | 5 |\n|---|---|---|---|---|\n| a | b | c | d | e |";
        // Bảng to có từ trước (quá giới hạn của ô sửa) cũng vẽ thành bảng, như cửa sổ Ghi chú.
        let cells = |row: &str| row.split(' ').map(Inline::text).collect::<Vec<_>>();
        assert_eq!(
            lines_of(wide),
            vec![Line::Table(vec![cells("1 2 3 4 5"), cells("a b c d e")])]
        );
        // Một dòng có `|` mà không có dòng kẻ bên dưới thì chỉ là chữ.
        assert_eq!(lines_of("| chỉ là chữ |"), vec![text("chỉ là chữ")]);
    }

    #[test]
    fn o_bang_co_dau_gach_dung() {
        assert_eq!(table_cells("| a \\| b | c |"), vec!["a \\| b", "c"]);
        assert_eq!(table_cells("|a|b"), vec!["a", "b"]);
        assert_eq!(table_cells("| x \\|"), vec!["x \\|"]);
        assert_eq!(Inline::parse("", "a \\| b").value, "a | b");
    }

    #[test]
    fn markdown_viet_sai_khong_lam_hong_to_giay() {
        for md in [
            "**chưa đóng",
            "*nghiêng dở",
            "[link dở",
            "| A | B |\n|---|\n| 1 | 2 | 3 |",
            "```\n```",
            "```\nkhông đóng",
            "###",
            "-",
            "|",
            "| |\n| - |",
            "\\",
            "<script>alert(1)</script>",
            "[độc](javascript:alert(1))",
            "![ảnh](notes-images/../notes.json)",
        ] {
            let lines = lines_of(md);
            for line in &lines {
                if let Line::Text { text, .. } | Line::Check { text, .. } = line {
                    assert!(
                        text.links.iter().all(|link| link.url.starts_with("http")),
                        "{md}: link {:?}",
                        text.links
                    );
                }
                assert!(!matches!(line, Line::Image(_)), "{md}: ảnh không phải của ghi chú");
            }
        }
        assert_eq!(lines_of("**chưa đóng"), vec![text("**chưa đóng")]);
    }

    #[test]
    fn to_moi_tim_cho_trong_theo_cot() {
        let bounds = Bounds {
            left: 0.0,
            right: 1000.0,
            top: 0.0,
            floor: 600.0,
        };
        let first = free_spot(&[], 200.0, &bounds, 0);
        assert_eq!(
            first,
            Point {
                x: 1000.0 - MARGIN - WIDTH,
                y: MARGIN
            }
        );
        let second = free_spot(&[(first, 200.0)], 200.0, &bounds, 1);
        assert_eq!(second.x, first.x, "cùng cột, bên dưới");
        assert!(second.y >= first.y + 200.0 + SPACING);
        // Cột đầy thì sang cột bên trái.
        let third = free_spot(&[(first, 200.0), (second, 200.0)], 200.0, &bounds, 2);
        assert_eq!(third.x, first.x - WIDTH - SPACING);
    }

    #[test]
    fn khong_ra_khoi_man_hinh() {
        let bounds = Bounds {
            left: 0.0,
            right: 1000.0,
            top: 0.0,
            floor: 600.0,
        };
        assert_eq!(
            clamp(Point { x: 950.0, y: -20.0 }, 100.0, &bounds),
            Point {
                x: 1000.0 - WIDTH,
                y: 0.0
            }
        );
        assert_eq!(
            clamp(Point { x: -5.0, y: 590.0 }, 100.0, &bounds),
            Point {
                x: 0.0,
                y: 600.0 - 100.0 - SHADOW
            }
        );
    }
}
