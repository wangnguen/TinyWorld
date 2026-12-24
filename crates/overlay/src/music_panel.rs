//! Music panel, opened with the button on the music corner (`corner_button.rs`) and placed right above the room. A small
//! card of fixed size (it does not follow the pet size), drawn like the temperature tag and the buttons beside a pet
//! (cream with a dark purple border): the title (long ones scroll in a loop) with the buttons that change the furniture
//! and close the corner; a seek bar with times on both sides; previous, play/pause, next; the volume of the playing app;
//! the button for the playlist (`list.rs`, a card above the panel). Click or drag the two bars to seek and set the
//! volume; the wheel sets the volume on the panel and scrolls on the list.
//!
//! Commands for the app (`media::control`, `media::set_app_volume`) run on a background thread (`Remote`): changing the
//! song can wait a few seconds for the app to report the new one.

use crate::gfx::{Color, Gfx, Group, Layer, point, scale};
use crate::sim::terrain::Bounds;
use crate::sim::{Point, js_round};
use anyhow::Result;
use std::sync::mpsc::{self, Sender};
use tinyworld_backend::media::{self, Control};
use windows::Win32::Graphics::Direct2D::{D2D1_ELLIPSE, D2D1_ROUNDED_RECT};
use windows::Win32::Graphics::DirectWrite::{DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteTextLayout};

mod input;
mod list;
pub use input::LinkInput;

use list::ListCard;
pub use list::Row;

/// Cỡ bảng (CSS pixel).
pub const WIDTH: f64 = 212.0;
pub const HEIGHT: f64 = 70.0;
/// Cách mái phòng.
const GAP: f64 = 6.0;
/// Con trỏ cách bảng chừng này vẫn tính là trên bảng.
const SLACK: f64 = 8.0;
const BORDER: f32 = 2.0;
const SHADOW: f32 = 2.0;
const RADIUS: f32 = 9.0;
const PAD: f32 = 10.0;
const TITLE_Y: f32 = 6.0;
const TITLE_SIZE: f32 = 12.0;
const TITLE_LINE: f32 = 16.0;
/// Khung tên bài rộng chừng này; tên dài hơn thì chạy chữ: đứng yên `MARQUEE_PAUSE` giây, trôi sang trái
/// `MARQUEE_SPEED` px/giây, bản sau theo sát cách `MARQUEE_GAP`, hết một vòng thì lặp lại.
const TITLE_WIDTH: f32 = CORNER_BUTTONS[0].1 - CORNER_R - 6.0 - PAD;
const MARQUEE_PAUSE: f64 = 1.5;
const MARQUEE_SPEED: f64 = 28.0;
const MARQUEE_GAP: f32 = 36.0;
const TIME_SIZE: f32 = 10.0;
const TIME_LINE: f32 = 13.0;
const TIME_WIDTH: f32 = 32.0;
/// Thanh tua: tâm theo chiều dọc, mép trái, mép phải.
const SEEK_Y: f32 = 32.0;
const SEEK_LEFT: f32 = PAD + TIME_WIDTH + 2.0;
const SEEK_RIGHT: f32 = WIDTH as f32 - PAD - TIME_WIDTH - 2.0;
const BAR: f32 = 4.0;
const KNOB: f32 = 5.0;
/// Hàng nút: tâm theo chiều dọc; tâm x và bán kính của nút bài trước, phát/dừng, bài sau.
const CONTROLS_Y: f32 = 53.0;
const BUTTONS: [(Part, f32, f32); 3] = [
    (Part::Prev, 26.0, 10.0),
    (Part::Play, 53.0, 12.5),
    (Part::Next, 80.0, 10.0),
];
const ICON: f32 = 14.0;
/// Buttons for the corner itself at the end of the title row: center x; shared center y, radius and icon size.
const CORNER_BUTTONS: [(Part, f32); 2] = [
    (Part::Shuffle, WIDTH as f32 - PAD - 27.0),
    (Part::Close, WIDTH as f32 - PAD - 7.0),
];
const CORNER_Y: f32 = 14.0;
const CORNER_R: f32 = 8.0;
const CORNER_ICON: f32 = 13.0;
/// Hình loa và thanh âm lượng.
const SPEAKER_X: f32 = 100.0;
const VOLUME_LEFT: f32 = 122.0;
const VOLUME_RIGHT: f32 = 168.0;
/// Nút mở danh sách nhạc: tâm x, bán kính.
const LIST_X: f32 = WIDTH as f32 - PAD - 9.0;
const LIST_R: f32 = 9.0;
/// Một nấc lăn chuột (120) đổi âm lượng chừng này.
const WHEEL_STEP: f32 = 0.05;
const FADE_SECONDS: f32 = 0.12;

const INK: Color = Color::hex(0x2a2340, 1.0);
const PAPER: Color = Color::hex(0xfffaf0, 1.0);
const HOT: Color = Color::hex(0xffe08a, 1.0);
const TRACK: Color = Color::hex(0xe2d8c6, 1.0);
const FILL: Color = Color::hex(0x6b5ca5, 1.0);
const MUTED: Color = Color::hex(0x8a8398, 1.0);
const INK_HEX: &str = "#2a2340";
const MUTED_HEX: &str = "#a49db3";

/// Phần bấm được của bảng.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Prev,
    Play,
    Next,
    Seek,
    Volume,
    /// Nút mở, đóng danh sách nhạc.
    List,
    /// Một bài trong danh sách (chỉ số trong danh sách).
    Row(usize),
    Add,
    Remove(usize),
    /// Nút bật, tắt Tự phát tiếp trên thẻ danh sách.
    Auto,
    /// Changes the player, speakers and rug of the corner.
    Shuffle,
    /// Closes the corner.
    Close,
}

/// Bài đang phát như bảng hiện.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub title: String,
    pub playing: bool,
    /// Độ dài bài (giây), 0 nếu app không báo (thanh tua ẩn).
    pub duration: f64,
    /// Vị trí (giây); đang kéo thanh tua thì là chỗ sẽ tua tới.
    pub position: f64,
    pub can_seek: bool,
    pub can_play: bool,
    /// Bài trước, bài sau bấm được (app cho chuyển bài, hoặc tua được để chuyển thay).
    pub can_prev: bool,
    pub can_next: bool,
    /// Âm lượng của app (0–1), `None` nếu chưa đọc được (app không phát tiếng).
    pub volume: Option<f32>,
}

/// Những gì đã vẽ: khác thì vẽ lại.
#[derive(Clone, PartialEq)]
struct Drawn {
    playing: bool,
    duration: i64,
    position: i64,
    /// Chỗ núm tua (phần nghìn).
    seek: i64,
    can: (bool, bool, bool, bool),
    volume: Option<i32>,
    hot: Option<Part>,
    list_open: bool,
    px: f64,
}

/// Tên bài đã dàn chữ (một dòng, không cắt) cho một cỡ màn hình.
struct Title {
    text: String,
    px: f64,
    layout: IDWriteTextLayout,
    /// Bề ngang chữ (CSS pixel).
    width: f32,
    /// Lúc bắt đầu hiện tên này (giây, `place` `now`): chạy chữ tính từ đây.
    since: f64,
}

pub struct MusicPanel {
    /// Nhóm riêng để đưa bảng lên trên các pet lúc hiện.
    group: Group,
    layer: Layer,
    /// Lớp riêng cho tên bài nằm trên thân bảng: chạy chữ chỉ vẽ lại lớp nhỏ này.
    title_layer: Layer,
    shown: bool,
    /// Góc trên trái của bảng (CSS pixel) lúc đang hiện.
    origin: Option<Point>,
    hot: Option<Part>,
    drawn: Option<Drawn>,
    title: Option<Title>,
    /// Chỗ chữ đã vẽ (pixel màn hình đã trôi sang trái).
    title_drawn: Option<i64>,
    /// Thẻ danh sách nhạc và nó đang mở không (bấm nút danh sách).
    list: ListCard,
    list_open: bool,
}

/// "m:ss" (hay "h:mm:ss" cho bài dài từ một giờ).
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).floor() as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Chỗ đặt bảng (góc trên trái, CSS pixel): giữa góc nhạc (`left`–`right`), đáy cách mái phòng (`roof`) `GAP`; không ra
/// khỏi `bounds`.
pub fn spot(left: f64, right: f64, roof: f64, bounds: &Bounds) -> Point {
    let x = ((left + right - WIDTH) / 2.0)
        .max(bounds.left + 4.0)
        .min(bounds.right - 4.0 - WIDTH);
    let y = (roof - GAP - HEIGHT).max(bounds.top + 4.0);
    Point { x, y }
}

/// Phần bấm được ở `(x, y)` (toạ độ trong bảng); `None` là chỗ trống.
fn part_at(x: f32, y: f32) -> Option<Part> {
    for (part, cx, r) in BUTTONS {
        if (x - cx).hypot(y - CONTROLS_Y) <= r + 2.0 {
            return Some(part);
        }
    }
    for (part, cx) in CORNER_BUTTONS {
        if (x - cx).hypot(y - CORNER_Y) <= CORNER_R + 1.0 {
            return Some(part);
        }
    }
    if (SEEK_LEFT - 6.0..=SEEK_RIGHT + 6.0).contains(&x) && (y - SEEK_Y).abs() <= 7.0 {
        return Some(Part::Seek);
    }
    if (VOLUME_LEFT - 6.0..=VOLUME_RIGHT + 4.0).contains(&x) && (y - CONTROLS_Y).abs() <= 8.0 {
        return Some(Part::Volume);
    }
    if (x - LIST_X).hypot(y - CONTROLS_Y) <= LIST_R + 2.0 {
        return Some(Part::List);
    }
    None
}

/// Tỉ lệ (0–1) theo chiều ngang trên thanh từ `left` tới `right`.
fn fraction(x: f32, left: f32, right: f32) -> f32 {
    ((x - left) / (right - left)).clamp(0.0, 1.0)
}

impl MusicPanel {
    pub fn new(gfx: &Gfx) -> Result<Self> {
        let group = gfx.group()?;
        let mut layer = gfx.layer(Some(&group))?;
        layer.set_visible(false)?;
        let mut title_layer = gfx.layer(Some(&group))?;
        title_layer.set_visible(false)?;
        let list = ListCard::new(gfx, &group)?;
        Ok(Self {
            list,
            list_open: false,
            group,
            layer,
            title_layer,
            shown: false,
            origin: None,
            hot: None,
            drawn: None,
            title: None,
            title_drawn: None,
        })
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Tên bài đang chạy chữ (dài hơn khung): cần vẽ lại liên tục cho mượt.
    pub fn scrolling(&self) -> bool {
        self.shown && (self.list.scrolling() || self.title.as_ref().is_some_and(|t| t.width > TITLE_WIDTH))
    }

    pub fn set_editing(&mut self, editing: bool) {
        self.list.set_editing(editing);
    }

    /// Tự phát tiếp đang bật (nút trên thẻ danh sách sáng).
    pub fn set_autoplay(&mut self, on: bool) {
        self.list.set_autoplay(on);
    }

    pub fn input_origin(&self) -> Option<Point> {
        self.list.origin()
    }

    /// Danh sách nhạc đang mở.
    pub fn list_open(&self) -> bool {
        self.list_open
    }

    /// Mở hay đóng danh sách nhạc.
    pub fn toggle_list(&mut self) {
        self.list_open = !self.list_open;
    }

    /// `point` ở trên thẻ danh sách (lăn chuột ở đó là cuộn danh sách).
    pub fn over_list(&self, point: Point) -> bool {
        self.list.shown() && self.list.contains(point, 0.0)
    }

    /// Lăn chuột `delta` trên danh sách. Trả về có cuộn không.
    pub fn scroll_list(&mut self, delta: i32) -> bool {
        self.list.scroll(delta)
    }

    /// Phần bấm được dưới `point` (CSS pixel của overlay). Nút bị tắt (không chuyển bài được, không tua được) không tính.
    pub fn hit(&self, point: Point, state: Option<&State>) -> Option<Part> {
        if self.over_list(point) {
            return self.list.hit(point);
        }
        let origin = self.origin?;
        let part = part_at((point.x - origin.x) as f32, (point.y - origin.y) as f32)?;
        let state = state?;
        let enabled = match part {
            Part::Prev => state.can_prev,
            Part::Next => state.can_next,
            Part::Seek => state.can_seek && state.duration > 0.0,
            Part::Volume => state.volume.is_some(),
            Part::Play => state.can_play,
            Part::List | Part::Row(_) | Part::Add | Part::Remove(_) | Part::Auto | Part::Shuffle | Part::Close => true,
        };
        enabled.then_some(part)
    }

    /// `point` is on the seek bar or on previous, play and next, whether they can be used or not.
    pub fn over_transport(&self, point: Point) -> bool {
        !self.over_list(point)
            && self.origin.is_some_and(|o| {
                let part = part_at((point.x - o.x) as f32, (point.y - o.y) as f32);
                matches!(part, Some(Part::Prev | Part::Play | Part::Next | Part::Seek))
            })
    }

    /// Góc trên trái lúc đang hiện.
    pub fn origin(&self) -> Option<Point> {
        self.origin
    }

    /// `point` nằm trong bảng.
    pub fn contains(&self, point: Point) -> bool {
        self.origin
            .is_some_and(|o| point.x >= o.x && point.x <= o.x + WIDTH && point.y >= o.y && point.y <= o.y + HEIGHT)
            || self.over_list(point)
    }

    /// `point` nằm trên (hay sát) bảng.
    pub fn near(&self, point: Point) -> bool {
        self.origin.is_some_and(|o| {
            point.x >= o.x - SLACK
                && point.x <= o.x + WIDTH + SLACK
                && point.y >= o.y - SLACK
                && point.y <= o.y + HEIGHT + SLACK
        }) || (self.list.shown() && self.list.contains(point, SLACK))
    }

    /// Vị trí tua (giây) ứng với con trỏ ở `x` (CSS pixel của overlay), bài dài `duration`.
    pub fn seek_to(&self, x: f64, duration: f64) -> Option<f64> {
        let origin = self.origin?;
        Some(f64::from(fraction((x - origin.x) as f32, SEEK_LEFT, SEEK_RIGHT)) * duration)
    }

    /// Âm lượng (0–1) ứng với con trỏ ở `x`.
    pub fn volume_at(&self, x: f64) -> Option<f32> {
        let origin = self.origin?;
        Some(fraction((x - origin.x) as f32, VOLUME_LEFT, VOLUME_RIGHT))
    }

    /// Âm lượng sau khi lăn chuột `delta` (120 một nấc) từ `level`.
    pub fn wheel(level: f32, delta: i32) -> f32 {
        (level + delta as f32 / 120.0 * WHEEL_STEP).clamp(0.0, 1.0)
    }

    /// Đổi phần đang sáng (con trỏ nằm trên). Trả về `true` nếu có đổi.
    pub fn set_hot(&mut self, hot: Option<Part>) -> bool {
        let changed = self.list.set_hot(hot) | (hot != self.hot);
        self.hot = hot;
        changed
    }

    /// Đặt bảng ở `at` (`spot`) với bài `state` lúc `now` (giây, cho chạy chữ); `None` là ẩn. `rows`: các bài của
    /// danh sách nhạc (chỉ cần lúc danh sách đang mở).
    pub fn place(
        &mut self,
        gfx: &Gfx,
        state: Option<(&State, Point)>,
        rows: &[Row],
        bounds: &Bounds,
        now: f64,
        px: f64,
    ) -> Result<()> {
        let Some((state, at)) = state else {
            self.list.hide()?;
            self.list_open = false;
            if self.shown {
                self.shown = false;
                self.origin = None;
                self.hot = None;
                self.drawn = None;
                self.title = None;
                self.title_drawn = None;
                self.layer.set_visible(false)?;
                self.title_layer.set_visible(false)?;
            }
            return Ok(());
        };
        if !self.shown {
            self.shown = true;
            gfx.raise(&self.group)?;
            self.layer.set_visible(true)?;
            self.title_layer.set_visible(true)?;
            gfx.fade_in(&self.layer, FADE_SECONDS)?;
            gfx.fade_in(&self.title_layer, FADE_SECONDS)?;
        }
        self.place_title(gfx, &state.title, at, now, px)?;
        if self.list_open {
            self.list.place(gfx, rows, at, bounds, now, px)?;
        } else {
            self.list.hide()?;
        }
        self.origin = Some(at);
        let resized = self.layer.resize(
            gfx,
            (WIDTH * px).ceil() as u32,
            ((HEIGHT + f64::from(SHADOW)) * px).ceil() as u32,
        )?;
        let seek = if state.duration > 0.0 {
            (state.position / state.duration * 1000.0).round() as i64
        } else {
            0
        };
        let drawn = Drawn {
            playing: state.playing,
            duration: state.duration.floor() as i64,
            position: state.position.floor() as i64,
            seek,
            can: (state.can_prev, state.can_play, state.can_next, state.can_seek),
            volume: state.volume.map(|v| (v * 100.0).round() as i32),
            hot: self.hot,
            list_open: self.list_open,
            px,
        };
        if resized || self.drawn.as_ref() != Some(&drawn) {
            self.draw(gfx, state, px)?;
            self.drawn = Some(drawn);
        }
        self.layer.move_to(
            (js_round(at.x) * px).round() as f32,
            (js_round(at.y) * px).round() as f32,
        )
    }

    /// Tên bài ở lớp riêng: vừa khung thì đứng yên, dài hơn thì chạy chữ, lặp lại.
    fn place_title(&mut self, gfx: &Gfx, text: &str, at: Point, now: f64, px: f64) -> Result<()> {
        let k = px as f32;
        if self.title.as_ref().is_none_or(|t| t.text != text || t.px != px) {
            // Chữ dàn theo pixel màn hình cho nét, một dòng không xuống hàng.
            let format = gfx.text_format(TITLE_SIZE * k, 700, TITLE_LINE * k)?;
            unsafe { format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)? };
            let (layout, width, _) = gfx.layout(text, &format, f32::MAX)?;
            let since = self.title.as_ref().filter(|t| t.text == text).map_or(now, |t| t.since);
            self.title = Some(Title {
                text: text.to_owned(),
                px,
                layout,
                width: width / k,
                since,
            });
            self.title_drawn = None;
        }
        let Some(title) = &self.title else {
            return Ok(());
        };
        let shift = (marquee(title.width, TITLE_WIDTH, now - title.since) * px).round() as i64;
        let resized = self.title_layer.resize(
            gfx,
            (f64::from(TITLE_WIDTH) * px).ceil() as u32,
            (f64::from(TITLE_LINE) * px).ceil() as u32,
        )?;
        if resized || self.title_drawn != Some(shift) {
            self.title_drawn = Some(shift);
            let cycle = (title.width + MARQUEE_GAP) * k;
            let scrolling = title.width > TITLE_WIDTH;
            self.title_layer.draw(|canvas| {
                let ink = canvas.brush(INK)?;
                let x = -(shift as f32);
                canvas.text(&title.layout, x, 0.0, &ink);
                if scrolling {
                    canvas.text(&title.layout, x + cycle, 0.0, &ink);
                }
                Ok(())
            })?;
        }
        let (x, y) = (js_round(at.x) + f64::from(PAD), js_round(at.y) + f64::from(TITLE_Y));
        self.title_layer
            .move_to((x * px).round() as f32, (y * px).round() as f32)
    }

    fn draw(&self, gfx: &Gfx, state: &State, px: f64) -> Result<()> {
        let k = px as f32;
        let (w, h) = (WIDTH as f32, HEIGHT as f32);
        let seekable = state.duration > 0.0;
        let time_format = gfx.text_format(TIME_SIZE * k, 600, TIME_LINE * k)?;
        let times: Option<(IDWriteTextLayout, IDWriteTextLayout, f32)> = if seekable {
            let (left, _, _) = gfx.layout(&clock(state.position), &time_format, f32::MAX)?;
            let (right, width, _) = gfx.layout(&clock(state.duration), &time_format, f32::MAX)?;
            Some((left, right, width / k))
        } else {
            None
        };
        let hot = self.hot;
        let list_open = self.list_open;
        self.layer.draw(|canvas| {
            canvas.transform(&scale(k, k));
            let rounded = |x: f32, y: f32, w: f32, h: f32, r: f32| D2D1_ROUNDED_RECT {
                rect: crate::gfx::rect(x, y, w, h),
                radiusX: r,
                radiusY: r,
            };
            let circle = |cx: f32, cy: f32, r: f32| D2D1_ELLIPSE {
                point: point(cx, cy),
                radiusX: r,
                radiusY: r,
            };
            let ink = canvas.brush(INK)?;
            let paper = canvas.brush(PAPER)?;
            let light = canvas.brush(HOT)?;
            let track = canvas.brush(TRACK)?;
            let fill = canvas.brush(FILL)?;
            let muted = canvas.brush(MUTED)?;
            let shadow = canvas.brush(Color::rgba(42, 35, 64, 0.35))?;
            // Thanh ngang từ `left` tới `right` ở `y`, phần đã qua tới `at` (0–1), núm ở đó (`None`: thanh tắt).
            let bar = |left: f32, right: f32, y: f32, at: Option<f32>| unsafe {
                canvas
                    .dc
                    .FillRoundedRectangle(&rounded(left, y - BAR / 2.0, right - left, BAR, BAR / 2.0), &track);
                if let Some(at) = at {
                    let x = left + (right - left) * at;
                    if at > 0.0 {
                        canvas
                            .dc
                            .FillRoundedRectangle(&rounded(left, y - BAR / 2.0, x - left, BAR, BAR / 2.0), &fill);
                    }
                    canvas.dc.FillEllipse(&circle(x, y, KNOB), &ink);
                    canvas.dc.FillEllipse(&circle(x, y, KNOB - 1.5), &paper);
                }
            };
            unsafe {
                canvas
                    .dc
                    .FillRoundedRectangle(&rounded(0.0, SHADOW, w, h, RADIUS), &shadow);
                canvas.dc.FillRoundedRectangle(&rounded(0.0, 0.0, w, h, RADIUS), &ink);
                canvas.dc.FillRoundedRectangle(
                    &rounded(BORDER, BORDER, w - 2.0 * BORDER, h - 2.0 * BORDER, RADIUS - BORDER),
                    &paper,
                );
            }
            let can_seek = seekable && state.can_seek;
            if seekable {
                let at = (state.position / state.duration).clamp(0.0, 1.0) as f32;
                bar(SEEK_LEFT, SEEK_RIGHT, SEEK_Y, can_seek.then_some(at));
            }
            bar(VOLUME_LEFT, VOLUME_RIGHT, CONTROLS_Y, state.volume);
            for (part, cx, r) in BUTTONS {
                let fill = if hot == Some(part) { &light } else { &paper };
                unsafe {
                    canvas
                        .dc
                        .FillEllipse(&circle(cx, CONTROLS_Y + SHADOW / 2.0, r), &shadow);
                    canvas.dc.FillEllipse(&circle(cx, CONTROLS_Y, r), &ink);
                    canvas.dc.FillEllipse(&circle(cx, CONTROLS_Y, r - BORDER), fill);
                }
            }
            for (part, cx) in CORNER_BUTTONS {
                if hot == Some(part) {
                    unsafe { canvas.dc.FillEllipse(&circle(cx, CORNER_Y, CORNER_R), &light) };
                }
            }
            // Chữ, hình vẽ theo pixel màn hình cho nét: bỏ phép phóng to, tính chỗ bằng tay.
            canvas.reset();
            if let Some((left, right, right_width)) = &times {
                let y = (SEEK_Y - TIME_LINE / 2.0) * k;
                let brush = if can_seek { &ink } else { &muted };
                canvas.text(left, PAD * k, y, brush);
                canvas.text(right, (w - PAD - right_width).round() * k, y, brush);
            }
            for (part, cx, _) in BUTTONS {
                let enabled = match part {
                    Part::Prev => state.can_prev,
                    Part::Next => state.can_next,
                    _ => state.can_play,
                };
                let svg = button_svg(part, state.playing, if enabled { INK_HEX } else { MUTED_HEX });
                canvas.svg(&svg, (cx - ICON / 2.0) * k, (CONTROLS_Y - ICON / 2.0) * k, ICON * k)?;
            }
            for (part, cx) in CORNER_BUTTONS {
                canvas.svg(
                    &corner_svg(part, INK_HEX),
                    (cx - CORNER_ICON / 2.0) * k,
                    (CORNER_Y - CORNER_ICON / 2.0) * k,
                    CORNER_ICON * k,
                )?;
            }
            unsafe {
                canvas.dc.FillEllipse(
                    &circle(LIST_X * k, (CONTROLS_Y + SHADOW / 2.0) * k, LIST_R * k),
                    &shadow,
                );
                canvas
                    .dc
                    .FillEllipse(&circle(LIST_X * k, CONTROLS_Y * k, LIST_R * k), &ink);
                let fill = if hot == Some(Part::List) {
                    &light
                } else if list_open {
                    &track
                } else {
                    &paper
                };
                canvas
                    .dc
                    .FillEllipse(&circle(LIST_X * k, CONTROLS_Y * k, (LIST_R - BORDER) * k), fill);
            }
            let size = ICON - 2.0;
            canvas.svg(
                &list_svg(INK_HEX),
                (LIST_X - size / 2.0) * k,
                (CONTROLS_Y - size / 2.0) * k,
                size * k,
            )?;
            let speaker = speaker_svg(state.volume, if state.volume.is_some() { INK_HEX } else { MUTED_HEX });
            canvas.svg(&speaker, (SPEAKER_X - 8.0) * k, (CONTROLS_Y - 8.0) * k, 16.0 * k)?;
            Ok(())
        })
    }
}

/// Chữ dài `width` (CSS pixel) đã trôi sang trái bao nhiêu sau `elapsed` giây: vừa khung thì không trôi; dài hơn thì
/// đứng yên `MARQUEE_PAUSE` rồi trôi đều tới khi bản sau vào đúng chỗ bản đầu, lặp lại.
fn marquee(width: f32, available: f32, elapsed: f64) -> f64 {
    if width <= available {
        return 0.0;
    }
    let cycle = f64::from(width + MARQUEE_GAP);
    let period = MARQUEE_PAUSE + cycle / MARQUEE_SPEED;
    let phase = elapsed.max(0.0) % period;
    ((phase - MARQUEE_PAUSE).max(0.0) * MARQUEE_SPEED).min(cycle)
}

/// Hình trên nút (SVG 16×16, màu `ink`). Chuỗi cố định, không có gì người dùng nhập.
fn button_svg(part: Part, playing: bool, ink: &str) -> String {
    let body = match (part, playing) {
        (Part::Prev, _) => format!(
            r##"<path d="M3.6 3.2v9.6" stroke="{ink}" stroke-width="1.8" stroke-linecap="round"/><path d="M13 3.4v9.2L5.6 8z" fill="{ink}" stroke="{ink}" stroke-width=".8" stroke-linejoin="round"/>"##
        ),
        (Part::Next, _) => format!(
            r##"<path d="M12.4 3.2v9.6" stroke="{ink}" stroke-width="1.8" stroke-linecap="round"/><path d="M3 3.4v9.2L10.4 8z" fill="{ink}" stroke="{ink}" stroke-width=".8" stroke-linejoin="round"/>"##
        ),
        (_, true) => format!(
            r##"<rect x="3.6" y="3" width="3" height="10" rx=".8" fill="{ink}"/><rect x="9.4" y="3" width="3" height="10" rx=".8" fill="{ink}"/>"##
        ),
        (_, false) => format!(
            r##"<path d="M4.6 2.8v10.4L13.2 8z" fill="{ink}" stroke="{ink}" stroke-width="1" stroke-linejoin="round"/>"##
        ),
    };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">{body}</svg>"#)
}

/// Icons of the corner buttons (16×16 SVG): an armchair for the furniture, a cross to close.
fn corner_svg(part: Part, ink: &str) -> String {
    let body = match part {
        Part::Close => {
            format!(r##"<path d="M4 4l8 8M12 4l-8 8" stroke="{ink}" stroke-width="2" stroke-linecap="round"/>"##)
        }
        _ => format!(
            r##"<path d="M4.4 7V4.4a2 2 0 0 1 2-2h3.2a2 2 0 0 1 2 2V7" fill="none" stroke="{ink}" stroke-width="1.5"/><path d="M2 7.4a1.3 1.3 0 0 1 2.6 0v1.8h6.8V7.4a1.3 1.3 0 0 1 2.6 0v4.4H2z" fill="#d9c8ff" stroke="{ink}" stroke-width="1.4" stroke-linejoin="round"/><path d="M4 12v1.8M12 12v1.8" stroke="{ink}" stroke-width="1.5" stroke-linecap="round"/>"##
        ),
    };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">{body}</svg>"#)
}

/// Hình nút danh sách (SVG 16×16): ba gạch có chấm đầu dòng.
fn list_svg(ink: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><g fill="{ink}"><circle cx="3" cy="4" r="1.3"/><circle cx="3" cy="8" r="1.3"/><circle cx="3" cy="12" r="1.3"/></g><path d="M6.2 4h7.3M6.2 8h7.3M6.2 12h7.3" stroke="{ink}" stroke-width="1.6" stroke-linecap="round"/></svg>"##
    )
}

/// Hình loa (SVG 16×16): sóng theo âm lượng, tắt tiếng thì gạch chéo.
fn speaker_svg(volume: Option<f32>, ink: &str) -> String {
    let level = volume.unwrap_or(0.5);
    let cone = format!(
        r##"<path d="M2 6h2.6L8 3.2v9.6L4.6 10H2z" fill="{ink}" stroke="{ink}" stroke-width=".8" stroke-linejoin="round"/>"##
    );
    let waves = if level <= 0.0 {
        format!(r##"<path d="M10.4 6l3.6 4M14 6l-3.6 4" stroke="{ink}" stroke-width="1.5" stroke-linecap="round"/>"##)
    } else if level < 0.5 {
        format!(
            r##"<path d="M10.2 5.8a3 3 0 0 1 0 4.4" fill="none" stroke="{ink}" stroke-width="1.5" stroke-linecap="round"/>"##
        )
    } else {
        format!(
            r##"<path d="M10.2 5.8a3 3 0 0 1 0 4.4M12.2 3.8a5.8 5.8 0 0 1 0 8.4" fill="none" stroke="{ink}" stroke-width="1.5" stroke-linecap="round"/>"##
        )
    };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">{cone}{waves}</svg>"#)
}

/// Việc cho app đang phát, chạy ở luồng nền.
enum Job {
    SetVolume(String, f32),
    ReadVolume(String),
}

/// Gửi lệnh cho app đang phát mà không chặn vòng lặp chính. Âm lượng đi qua một luồng riêng, gom lệnh dồn (kéo thanh
/// âm lượng chỉ đặt lần cuối) rồi đọc lại báo về `on_volume`; chuyển bài, tua, phát/dừng mỗi lệnh một luồng (chuyển bài
/// có thể chờ vài giây).
pub struct Remote {
    volume: Sender<Job>,
}

impl Remote {
    pub fn spawn(on_volume: impl Fn(String, Option<f32>) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new().name("music-volume".into()).spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut jobs = vec![first];
                jobs.extend(rx.try_iter());
                // Chỉ lệnh đặt cuối cùng của mỗi app; đọc lại một lần mỗi app.
                let mut apps: Vec<String> = Vec::new();
                for (i, job) in jobs.iter().enumerate() {
                    let app = match job {
                        Job::SetVolume(app, level) => {
                            let later = jobs[i + 1..]
                                .iter()
                                .any(|j| matches!(j, Job::SetVolume(a, _) if a == app));
                            if !later {
                                media::set_app_volume(app, *level);
                            }
                            app
                        }
                        Job::ReadVolume(app) => app,
                    };
                    if !apps.contains(app) {
                        apps.push(app.clone());
                    }
                }
                for app in apps {
                    let level = media::app_volume(&app);
                    on_volume(app, level);
                }
            }
        });
        if let Err(e) = spawned {
            log!("Không tạo được luồng âm lượng: {e}");
        }
        Self { volume: tx }
    }

    pub fn read_volume(&self, app: &str) {
        let _ = self.volume.send(Job::ReadVolume(app.to_owned()));
    }

    pub fn set_volume(&self, app: &str, level: f32) {
        let _ = self.volume.send(Job::SetVolume(app.to_owned(), level.clamp(0.0, 1.0)));
    }

    /// Phát/dừng, chuyển bài, tua cho app `app`.
    pub fn control(&self, app: &str, control: Control) {
        let app = app.to_owned();
        let spawned = std::thread::Builder::new().name("music-control".into()).spawn(move || {
            if let Err(e) = media::control(Some(&app), control) {
                log!("Không điều khiển được nhạc ({control:?}): {e:?}");
            }
        });
        if let Err(e) = spawned {
            log!("Không tạo được luồng điều khiển nhạc: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gio_bai_hat() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(83.9), "1:23");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(clock(-3.0), "0:00");
    }

    #[test]
    fn bang_nam_tren_mai_phong_trong_man_hinh() {
        let bounds = Bounds {
            left: 0.0,
            right: 1000.0,
            top: 0.0,
            floor: 600.0,
        };
        let at = spot(820.0, 1000.0, 530.0, &bounds);
        assert!(at.x + WIDTH <= 996.0, "sát mép phải thì dời vào");
        assert_eq!(at.y, 530.0 - GAP - HEIGHT);
        let left = spot(0.0, 180.0, 530.0, &bounds);
        assert!(left.x >= 4.0);
    }

    #[test]
    fn bam_dung_phan_nao_cua_bang() {
        assert_eq!(part_at(26.0, CONTROLS_Y), Some(Part::Prev));
        assert_eq!(part_at(53.0, CONTROLS_Y + 10.0), Some(Part::Play));
        assert_eq!(part_at(80.0, CONTROLS_Y), Some(Part::Next));
        assert_eq!(part_at(WIDTH as f32 / 2.0, SEEK_Y + 2.0), Some(Part::Seek));
        assert_eq!(part_at(VOLUME_RIGHT, CONTROLS_Y), Some(Part::Volume));
        assert_eq!(part_at(PAD, TITLE_Y + 4.0), None, "tên bài không bấm được");
        for (part, x) in CORNER_BUTTONS {
            assert_eq!(part_at(x, CORNER_Y), Some(part));
            assert!(x + CORNER_R < WIDTH as f32 && x - CORNER_R > PAD + TITLE_WIDTH);
        }
        assert_eq!(
            part_at(SEEK_RIGHT, SEEK_Y),
            Some(Part::Seek),
            "the seek bar keeps its own room"
        );
        assert_eq!(fraction(SEEK_LEFT - 20.0, SEEK_LEFT, SEEK_RIGHT), 0.0);
        assert_eq!(fraction(SEEK_RIGHT + 20.0, SEEK_LEFT, SEEK_RIGHT), 1.0);
    }

    #[test]
    fn ten_dai_thi_chay_chu_lap_lai_ten_ngan_dung_yen() {
        assert_eq!(
            marquee(TITLE_WIDTH - 1.0, TITLE_WIDTH, 5.0),
            0.0,
            "vừa khung thì đứng yên"
        );
        let width = TITLE_WIDTH + 100.0;
        assert_eq!(marquee(width, TITLE_WIDTH, 1.0), 0.0, "đứng yên một lúc rồi mới chạy");
        let moved = marquee(width, TITLE_WIDTH, MARQUEE_PAUSE + 2.0);
        assert!((moved - 2.0 * MARQUEE_SPEED).abs() < 1e-6);
        let period = MARQUEE_PAUSE + f64::from(width + MARQUEE_GAP) / MARQUEE_SPEED;
        assert!(
            (marquee(width, TITLE_WIDTH, period + MARQUEE_PAUSE + 2.0) - moved).abs() < 1e-6,
            "hết vòng thì lặp lại"
        );
    }

    #[test]
    fn lan_chuot_chinh_am_luong_tung_nac() {
        assert!((MusicPanel::wheel(0.5, 120) - 0.55).abs() < 1e-6);
        assert!((MusicPanel::wheel(0.5, -240) - 0.4).abs() < 1e-6);
        assert_eq!(MusicPanel::wheel(0.98, 240), 1.0);
        assert_eq!(MusicPanel::wheel(0.02, -240), 0.0);
    }
}
