//! Thẻ danh sách nhạc của bảng điều khiển: bấm nút danh sách trên bảng thì mở ra ngay phía trên bảng, cùng bề ngang.
//! Dòng đầu ghi số bài; mỗi bài một dòng (số thứ tự, tên, dài quá thì chạy chữ), bài đang phát tô nền, dòng dưới con trỏ
//! sáng lên; bấm dòng nào phát bài đó. Hiện tối đa `ROWS` dòng, lăn chuột để cuộn. Danh sách trống thì một dòng chỉ cách
//! thêm bài. Dòng đầu có nút Tự phát tiếp (sáng khi bật) cạnh nút thêm bài.

use super::{Part, BORDER, INK, MUTED, PAPER, RADIUS, SHADOW, TRACK, WIDTH};
use crate::gfx::{scale, Color, Gfx, Group, Layer};
use crate::sim::terrain::Bounds;
use crate::sim::{js_round, Point};
use anyhow::Result;
use tinyworld_backend::i18n;
use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextLayout, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};

/// Số dòng bài hiện cùng lúc.
pub const ROWS: usize = 6;
const ROW: f32 = 20.0;
pub(super) const HEADER: f32 = 26.0;
const ACTION: f32 = 24.0;
pub(super) const PAD: f32 = 8.0;
pub(super) const FIELD: f32 = 24.0;
const INPUT_ROW: f32 = FIELD + 4.0;
/// Cách bảng điều khiển phía dưới.
const GAP: f64 = 4.0;
const NUMBER_WIDTH: f32 = 22.0;
const LABEL_WIDTH: f32 = WIDTH as f32 - 2.0 * PAD - NUMBER_WIDTH - ACTION;
const FONT: f32 = 11.0;
const LINE: f32 = 14.0;
const HOT: Color = Color::hex(0xffe08a, 1.0);

/// Một bài để hiện.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    /// Đang phát.
    pub current: bool,
}

struct Line {
    number: IDWriteTextLayout,
    label: IDWriteTextLayout,
    width: f32,
    since: f64,
}

/// Chỉ dàn chữ lại khi nội dung hoặc DPI đổi, kể cả khi chạy chữ ở 30 fps.
struct Text {
    header: IDWriteTextLayout,
    empty: Option<IDWriteTextLayout>,
    lines: Vec<Line>,
}

/// Những gì đã vẽ: khác thì vẽ lại.
#[derive(Clone, PartialEq)]
struct Drawn {
    rows: Vec<Row>,
    shifts: [i32; ROWS],
    scroll: usize,
    editing: bool,
    autoplay: bool,
    hot: Option<Part>,
    px: f64,
}

pub struct ListCard {
    layer: Layer,
    shown: bool,
    origin: Option<Point>,
    /// Số dòng đang có (để tính cỡ thẻ, chỗ bấm).
    count: usize,
    /// Giữ thẻ đứng yên khi xoá liên tiếp, tránh nút + nhảy xuống chỗ vừa bấm.
    capacity: usize,
    /// Dòng bài đầu tiên đang hiện.
    scroll: usize,
    editing: bool,
    autoplay: bool,
    hot: Option<Part>,
    drawn: Option<Drawn>,
    text: Option<Text>,
}

/// Bề cao thẻ khi có `count` bài (trống thì vẫn một dòng cho câu chỉ cách thêm).
fn height(count: usize, editing: bool) -> f64 {
    let rows = if editing {
        count.min(ROWS)
    } else {
        count.clamp(1, ROWS)
    };
    f64::from(rows_top(editing) + BORDER + ROW * rows as f32 + PAD / 2.0)
}

fn rows_top(editing: bool) -> f32 {
    BORDER + HEADER + if editing { INPUT_ROW } else { 0.0 }
}

fn hit(x: f64, y: f64, scroll: usize, count: usize, editing: bool) -> Option<Part> {
    let action = x >= WIDTH - f64::from(ACTION);
    let y = y - f64::from(BORDER + HEADER);
    if y < 0.0 {
        let auto = x >= WIDTH - f64::from(2.0 * ACTION);
        return if action {
            Some(Part::Add)
        } else {
            auto.then_some(Part::Auto)
        };
    }
    let y = y - if editing { f64::from(INPUT_ROW) } else { 0.0 };
    if y < 0.0 {
        return None;
    }
    let row = (y / f64::from(ROW)) as usize;
    let i = scroll + row;
    (row < ROWS && i < count).then_some(if action {
        Part::Remove(i)
    } else {
        Part::Row(i)
    })
}

impl ListCard {
    pub fn new(gfx: &Gfx, group: &Group) -> Result<Self> {
        let mut layer = gfx.layer(Some(group))?;
        layer.set_visible(false)?;
        Ok(Self {
            layer,
            shown: false,
            origin: None,
            count: 0,
            capacity: 0,
            scroll: 0,
            editing: false,
            autoplay: false,
            hot: None,
            drawn: None,
            text: None,
        })
    }

    pub fn scrolling(&self) -> bool {
        self.text
            .as_ref()
            .is_some_and(|text| text.lines.iter().any(|line| line.width > LABEL_WIDTH))
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    /// `point` nằm trong thẻ (có `slack` px dư mỗi bên).
    pub fn contains(&self, point: Point, slack: f64) -> bool {
        self.origin.is_some_and(|o| {
            point.x >= o.x - slack
                && point.x <= o.x + WIDTH + slack
                && point.y >= o.y - slack
                && point.y <= o.y + height(self.capacity, self.editing) + slack
        })
    }

    pub fn set_editing(&mut self, editing: bool) {
        self.editing = editing;
    }

    pub fn set_autoplay(&mut self, on: bool) {
        self.autoplay = on;
    }

    pub fn origin(&self) -> Option<Point> {
        self.origin
    }

    pub fn hit(&self, point: Point) -> Option<Part> {
        let o = self.origin?;
        hit(
            point.x - o.x,
            point.y - o.y,
            self.scroll,
            self.count,
            self.editing,
        )
    }

    /// Lăn chuột `delta` (120 một nấc) trên thẻ: cuộn một dòng mỗi nấc. Trả về có cuộn không.
    pub fn scroll(&mut self, delta: i32) -> bool {
        let max = self.count.saturating_sub(ROWS);
        let next = if delta > 0 {
            self.scroll.saturating_sub(1)
        } else {
            (self.scroll + 1).min(max)
        };
        let changed = next != self.scroll;
        self.scroll = next;
        changed
    }

    /// Đặt dòng sáng (con trỏ nằm trên). Trả về có đổi không.
    pub fn set_hot(&mut self, hot: Option<Part>) -> bool {
        let changed = hot != self.hot;
        self.hot = hot;
        changed
    }

    pub fn hide(&mut self) -> Result<()> {
        if self.shown {
            self.shown = false;
            self.origin = None;
            self.hot = None;
            self.drawn = None;
            self.text = None;
            self.layer.set_visible(false)?;
        }
        Ok(())
    }

    /// Hiện thẻ với các bài `rows` ngay trên bảng điều khiển (góc trên trái của bảng ở `panel`); không đủ chỗ phía trên
    /// thì xuống dưới bảng (`panel_height`).
    pub fn place(
        &mut self,
        gfx: &Gfx,
        rows: &[Row],
        panel: Point,
        panel_height: f64,
        bounds: &Bounds,
        now: f64,
        px: f64,
    ) -> Result<()> {
        if !self.shown {
            self.shown = true;
            self.capacity = 0;
            // Mới mở: cuộn tới bài đang phát.
            self.scroll = rows
                .iter()
                .position(|r| r.current)
                .map_or(0, |i| i.saturating_sub(ROWS / 2));
            self.layer.set_visible(true)?;
        }
        self.count = rows.len();
        self.capacity = self.capacity.max(self.count.min(ROWS));
        self.scroll = self.scroll.min(self.count.saturating_sub(ROWS));
        let h = height(self.capacity, self.editing);
        let above = panel.y - GAP - h;
        let y = if above >= bounds.top + 4.0 {
            above
        } else {
            panel.y + panel_height + GAP
        };
        let at = Point { x: panel.x, y };
        self.origin = Some(at);
        let resized = self.layer.resize(
            gfx,
            (WIDTH * px).ceil() as u32,
            ((h + f64::from(SHADOW)) * px).ceil() as u32,
        )?;
        let mut drawn = Drawn {
            shifts: [0; ROWS],
            rows: rows.to_vec(),
            scroll: self.scroll,
            editing: self.editing,
            autoplay: self.autoplay,
            hot: self.hot,
            px,
        };
        if self
            .drawn
            .as_ref()
            .is_none_or(|old| old.rows != drawn.rows || old.scroll != drawn.scroll || old.px != px)
        {
            self.text = Some(self.layout(gfx, &drawn, now)?);
        }
        let text = self.text.as_ref().expect("layout before draw");
        for (shift, line) in drawn.shifts.iter_mut().zip(&text.lines) {
            *shift =
                (super::marquee(line.width, LABEL_WIDTH, now - line.since) * px).round() as i32;
        }
        if resized || self.drawn.as_ref() != Some(&drawn) {
            self.draw(&drawn, text, h as f32)?;
            self.drawn = Some(drawn);
        }
        self.layer.move_to(
            (js_round(at.x) * px).round() as f32,
            (js_round(at.y) * px).round() as f32,
        )
    }

    fn layout(&self, gfx: &Gfx, drawn: &Drawn, now: f64) -> Result<Text> {
        let k = drawn.px as f32;
        let w = WIDTH as f32;
        let bold = gfx.text_format(FONT * k, 700, LINE * k)?;
        let plain = gfx.text_format(FONT * k, 400, LINE * k)?;
        let one_line = |text: &str, format, width: f32| -> Result<IDWriteTextLayout> {
            let (layout, _, _) = gfx.layout(text, format, width * k)?;
            unsafe {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                layout.SetTrimming(&trimming, &gfx.ellipsis(format)?)?;
            }
            Ok(layout)
        };
        let inner = w - 2.0 * PAD;
        let header = if drawn.rows.is_empty() {
            one_line(&i18n::t("musicPanel.title"), &bold, inner - 2.0 * ACTION)?
        } else {
            let count = drawn.rows.len();
            one_line(
                &i18n::tf("musicPanel.count", &[("count", &count)]),
                &bold,
                inner - 2.0 * ACTION,
            )?
        };
        let empty = if drawn.rows.is_empty() {
            Some(one_line(&i18n::t("musicPanel.empty"), &plain, inner)?)
        } else {
            None
        };
        let mut lines = Vec::with_capacity(ROWS);
        for (i, row) in drawn.rows.iter().enumerate().skip(drawn.scroll).take(ROWS) {
            let format = if row.current { &bold } else { &plain };
            let (label, width, _) = gfx.layout(&row.label, format, f32::MAX)?;
            // Cuộn một dòng vẫn giữ nhịp của các bài còn thấy trên thẻ.
            let since = self
                .drawn
                .as_ref()
                .zip(self.text.as_ref())
                .and_then(|(old, text)| {
                    let previous = old.rows.get(i)?;
                    let line = text.lines.get(i.checked_sub(old.scroll)?)?;
                    (previous.label == row.label && line.width > LABEL_WIDTH).then_some(line.since)
                })
                .unwrap_or(now);
            lines.push(Line {
                number: one_line(&format!("{}.", i + 1), &plain, NUMBER_WIDTH)?,
                label,
                width: width / k,
                since,
            });
        }
        Ok(Text {
            header,
            empty,
            lines,
        })
    }

    fn draw(&self, drawn: &Drawn, text: &Text, h: f32) -> Result<()> {
        let k = drawn.px as f32;
        let w = WIDTH as f32;
        let inner = w - 2.0 * PAD;
        let top = rows_top(drawn.editing);
        let more_above = drawn.scroll > 0;
        let more_below = drawn.scroll + ROWS < drawn.rows.len();
        self.layer.draw(|canvas| {
            canvas.transform(&scale(k, k));
            let rounded = |x: f32, y: f32, w: f32, h: f32, r: f32| D2D1_ROUNDED_RECT {
                rect: crate::gfx::rect(x, y, w, h),
                radiusX: r,
                radiusY: r,
            };
            let ink = canvas.brush(INK)?;
            let paper = canvas.brush(PAPER)?;
            let track = canvas.brush(TRACK)?;
            let hot = canvas.brush(HOT)?;
            let muted = canvas.brush(MUTED)?;
            let shadow = canvas.brush(Color::rgba(42, 35, 64, 0.35))?;
            unsafe {
                canvas
                    .dc
                    .FillRoundedRectangle(&rounded(0.0, SHADOW, w, h, RADIUS), &shadow);
                canvas
                    .dc
                    .FillRoundedRectangle(&rounded(0.0, 0.0, w, h, RADIUS), &ink);
                canvas.dc.FillRoundedRectangle(
                    &rounded(
                        BORDER,
                        BORDER,
                        w - 2.0 * BORDER,
                        h - 2.0 * BORDER,
                        RADIUS - BORDER,
                    ),
                    &paper,
                );
                let x = w - ACTION / 2.0 - 2.0;
                let cy = BORDER + HEADER / 2.0 - 1.0;
                if drawn.hot == Some(Part::Add) {
                    canvas
                        .dc
                        .FillRoundedRectangle(&rounded(x - 9.0, cy - 9.0, 18.0, 18.0, 5.0), &hot);
                }
                let auto_x = x - ACTION;
                if drawn.hot == Some(Part::Auto) || drawn.autoplay {
                    let fill = if drawn.hot == Some(Part::Auto) { &hot } else { &track };
                    canvas
                        .dc
                        .FillRoundedRectangle(&rounded(auto_x - 9.0, cy - 9.0, 18.0, 18.0, 5.0), fill);
                }
                let pen = ink.clone().into();
                if drawn.editing {
                    canvas.line((x - 4.0, cy - 4.0), (x + 4.0, cy + 4.0), &pen, 1.6);
                    canvas.line((x - 4.0, cy + 4.0), (x + 4.0, cy - 4.0), &pen, 1.6);
                    let field = rounded(PAD, BORDER + HEADER, inner, FIELD, 6.0);
                    canvas
                        .dc
                        .FillRoundedRectangle(&field, &canvas.brush(Color::hex(0xffffff, 1.0))?);
                    canvas
                        .dc
                        .DrawRoundedRectangle(&field, &canvas.brush(super::FILL)?, 1.2, None);
                } else {
                    canvas.line((x - 5.0, cy), (x + 5.0, cy), &pen, 1.8);
                    canvas.line((x, cy - 5.0), (x, cy + 5.0), &pen, 1.8);
                    canvas.dc.FillRectangle(
                        &crate::gfx::rect(PAD, BORDER + HEADER - 2.0, w - 2.0 * PAD, 1.0),
                        &track,
                    );
                }
                for (n, row) in drawn.rows.iter().skip(drawn.scroll).take(ROWS).enumerate() {
                    let i = drawn.scroll + n;
                    let y = top + n as f32 * ROW;
                    let remove = drawn.hot == Some(Part::Remove(i));
                    let hover = remove || drawn.hot == Some(Part::Row(i));
                    let fill = if hover {
                        Some(&hot)
                    } else if row.current {
                        Some(&track)
                    } else {
                        None
                    };
                    if let Some(fill) = fill {
                        canvas.dc.FillRoundedRectangle(
                            &rounded(PAD / 2.0, y + 1.0, w - PAD, ROW - 2.0, 5.0),
                            fill,
                        );
                    }
                    if hover {
                        let cy = y + ROW / 2.0;
                        if remove {
                            canvas.dc.FillRoundedRectangle(
                                &rounded(x - 8.0, cy - 8.0, 16.0, 16.0, 4.0),
                                &paper,
                            );
                        }
                        canvas.line((x - 4.0, cy - 4.0), (x + 4.0, cy + 4.0), &pen, 1.7);
                        canvas.line((x - 4.0, cy + 4.0), (x + 4.0, cy - 4.0), &pen, 1.7);
                    }
                }
            }
            // Còn bài phía trên, phía dưới: chấm nhỏ ở mép phải.
            if more_above {
                canvas.fill_circle(w - ACTION, top + 4.0, 1.5, &muted.clone().into());
            }
            if more_below {
                canvas.fill_circle(
                    w - ACTION,
                    h - PAD / 2.0 - BORDER - 3.0,
                    1.5,
                    &muted.clone().into(),
                );
            }
            // Chữ theo pixel màn hình cho nét.
            canvas.reset();
            let text_y = |y: f32| ((y + (ROW - LINE) / 2.0) * k).round();
            canvas.text(&text.header, PAD * k, text_y(BORDER + 2.0), &ink);
            let ink_hex = if drawn.autoplay { super::INK_HEX } else { super::MUTED_HEX };
            let size = 14.0;
            let (auto_x, cy) = (w - ACTION / 2.0 - 2.0 - ACTION, BORDER + HEADER / 2.0 - 1.0);
            canvas.svg(&autoplay_svg(ink_hex), ((auto_x - size / 2.0) * k).round(), ((cy - size / 2.0) * k).round(), size * k)?;
            if let Some(empty) = text.empty.as_ref().filter(|_| !drawn.editing) {
                canvas.text(empty, PAD * k, text_y(BORDER + HEADER), &muted);
            }
            let left = ((PAD + NUMBER_WIDTH) * k).round();
            for (n, line) in text.lines.iter().enumerate() {
                let row_y = top + n as f32 * ROW;
                let y = text_y(row_y);
                canvas.text(&line.number, PAD * k, y, &muted);
                canvas.push_clip(left, row_y * k, LABEL_WIDTH * k, ROW * k);
                let x = left - drawn.shifts[n] as f32;
                canvas.text(&line.label, x, y, &ink);
                if line.width > LABEL_WIDTH {
                    let cycle = ((line.width + super::MARQUEE_GAP) * k).round();
                    canvas.text(&line.label, x + cycle, y, &ink);
                }
                canvas.pop_clip();
            }
            Ok(())
        })
    }
}

/// Hình nút Tự phát tiếp (SVG 16×16): hai mũi tên nối vòng.
fn autoplay_svg(ink: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3 7.5V6.5a2.5 2.5 0 0 1 2.5-2.5H12M10 2l2 2-2 2M13 8.5v1a2.5 2.5 0 0 1-2.5 2.5H4M6 14l-2-2 2-2" fill="none" stroke="{ink}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_vua_bang_chinh_nhung_dai_hon_o_trong_danh_sach() {
        use super::super::{marquee, MARQUEE_PAUSE, TITLE_WIDTH};
        let width = LABEL_WIDTH + 10.0;
        let elapsed = MARQUEE_PAUSE + 1.0;
        assert_eq!(marquee(LABEL_WIDTH, LABEL_WIDTH, elapsed), 0.0);
        assert_eq!(marquee(width, TITLE_WIDTH, elapsed), 0.0);
        assert!(marquee(width, LABEL_WIDTH, elapsed) > 0.0);
    }

    #[test]
    fn add_play_and_remove_have_separate_targets() {
        let x = WIDTH - 14.0;
        let y = f64::from(BORDER + HEADER + ROW / 2.0);
        assert_eq!(hit(x, y, 0, 1, true), None);
        assert_eq!(
            hit(x, y + f64::from(INPUT_ROW), 0, 1, true),
            Some(Part::Remove(0))
        );
        assert_eq!(hit(x, 12.0, 0, 0, false), Some(Part::Add));
        assert_eq!(hit(x - f64::from(ACTION), 12.0, 0, 0, false), Some(Part::Auto));
        assert_eq!(hit(x - f64::from(ACTION), 12.0, 0, 3, true), Some(Part::Auto), "cả lúc đang nhập link");
        assert_eq!(hit(20.0, 12.0, 0, 3, false), None, "chữ đầu thẻ không bấm được");
        assert_eq!(hit(x, y, 0, 0, false), None);
        assert_eq!(hit(20.0, y, 3, 10, false), Some(Part::Row(3)));
        assert_eq!(hit(x, y, 3, 10, false), Some(Part::Remove(3)));
        assert_eq!(hit(x, y + f64::from(ROW), 3, 4, false), None);
    }

    #[test]
    fn the_cao_theo_so_bai_toi_da_sau_dong() {
        assert_eq!(height(0, false), height(1, false), "trống vẫn một dòng");
        assert!(height(3, false) > height(1, false));
        assert_eq!(height(20, false), height(ROWS, false));
    }
}
