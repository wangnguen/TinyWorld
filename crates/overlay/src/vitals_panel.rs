//! The load of the computer (`tinyworld_backend::vitals`) and what is left of the plans of the AI tools
//! (`tinyworld_backend::ai_limits`): a strip, and a card with the details that opens while the pointer rests on the strip
//! (`Peek`) and hangs on it. The strip stands in the free room of the taskbar (`Shelf`), where it covers nothing, in a
//! small window of its own (`ShelfStrip`). The open tasks of the work site can stand on it too, with a card of their own.
//! Or it stands on the screen, in a corner or where the user dragged it; there a plain click goes on to what lies below.
//! `bits` and `rows` decide what the two say, `paint_strip` and `paint_card` draw that, only when something changed.
//! The title of a task that is too long runs below the pointer (`Running`), on a layer of its own above the card.

use crate::gfx::{Canvas, Color, Gfx, Layer, scale};
use crate::marquee::{self, marquee};
use crate::sim::terrain::Bounds;
use crate::sim::{Point, Rect};
use crate::strip_window::StripWindow;
use anyhow::Result;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tinyworld_backend::ai_limits::{Limits, State, Tool, WEEK_MINUTES, Window};
use tinyworld_backend::geometry::{Geometry, PhysicalRect};
use tinyworld_backend::i18n::Lang;
use tinyworld_backend::settings::{VitalsBack, VitalsItem, VitalsLayout, VitalsPlace};
use tinyworld_backend::storage::write_atomic;
use tinyworld_backend::taskbar::Taskbar;
use tinyworld_backend::vitals::Vitals;
use tinyworld_backend::work::{Brief, Label};
use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::Win32::Graphics::DirectComposition::IDCompositionTarget;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteTextFormat,
    IDWriteTextLayout,
};

/// Where the user left the strip.
pub const FILE: &str = "vitals.json";

// Sizes in CSS pixels.
const FONT: f32 = 11.0;
const LINE: f32 = 14.0;
const STRIP_HEIGHT: f64 = 19.0;
const STRIP_PAD: f64 = 8.0;
/// The same for values below each other.
const COLUMN_ROW: f64 = 15.0;
const COLUMN_PAD: f64 = 4.0;
const COLUMN_GAP: f64 = 10.0;
/// Between a name and its value, between two values, and between the computer and the tools.
const VALUE_GAP: f64 = 3.0;
const BIT_GAP: f64 = 8.0;
const GROUP_GAP: f64 = 15.0;
/// Distance from the edges of the screen. At the top right a line stays left of the window buttons and the icons many
/// title bars have beside them, and a column below them.
const FROM_EDGE: f64 = 6.0;
const BUTTONS: (f64, f64) = (300.0, 44.0);
/// On the taskbar the values stand in columns of two rows, or of one on a low taskbar.
const SHELF_ROW: f64 = 16.0;
const SHELF_LABEL_GAP: f64 = 7.0;
const SHELF_COLUMN_GAP: f64 = 14.0;
/// Between the strip and the buttons of the taskbar, and the least room worth using.
const SHELF_GAP: f64 = 6.0;
const SHELF_LEAST: f64 = 96.0;
const SHELF_PULL: f64 = 40.0;
/// The button to sign in: its height at most, the air around its words, and more air before it in a line.
const PILL: f64 = 18.0;
const PILL_PAD: f64 = 7.0;
const PILL_GAP: f64 = 2.0;

const WIDTH: f64 = 262.0;
/// The card with the tasks has whole titles in it.
const TASKS_WIDTH: f64 = 350.0;
const TASK_ROW: f64 = 20.0;
/// The most room for the number of a task, for what is new in it and for its issues, and the size of the sign for its
/// status.
const NUMBER: f32 = 60.0;
const NEWS: f32 = 70.0;
const ISSUES: f32 = 70.0;
const SIGN: f32 = 12.0;
/// Seconds until a title below the pointer runs. Its beginning could already be read.
const SOON: f64 = 0.3;
/// CSS pixels per second. Somebody who points at a title wants to read the rest of it.
const SPEED: f64 = 40.0;
/// Tasks on the card. The Notes window has all of them.
const TASKS: usize = 24;
const RADIUS: f32 = 9.0;
/// Between the strip and the card.
const GAP: f64 = 4.0;
/// Some digits take a little more room than others. Up to this much is no reason to move everything beside them.
const SLACK: f64 = 1.0;
/// The open card does not follow the strip for less than this: the pointer is on it.
const STILL: f64 = 24.0;
const PAD: f64 = 12.0;
const PAD_Y: f64 = 7.0;
const HEAD: f64 = 22.0;
const ROW: f64 = 17.0;
/// The name of a tool, with some air above it.
const TITLE: f64 = 21.0;
const BUTTON_ROW: f64 = 30.0;
const DIVIDER: f64 = 9.0;
/// The columns of a row: name, bar, percent and the rest. The last two end at these places.
const LABEL: f64 = 60.0;
const BAR: (f64, f64, f64) = (PAD + LABEL + 5.0, 56.0, 5.0);
const PERCENT_END: f64 = 166.0;
/// The icons at the end of the first line: room for each, and the size of the picture.
const ICON_ROOM: f64 = 22.0;
const ICON: f32 = 12.0;
const FADE_SECONDS: f32 = 0.12;

const CARD_BACK: Color = Color::hex(0x0f1930, 0.94);
const EDGE: Color = Color::hex(0xffffff, 0.16);
const TRACK: Color = Color::hex(0xffffff, 0.16);
const HOT: Color = Color::hex(0xffffff, 0.2);
/// The same on a light taskbar, and the background below the pointer on a dark and on a light one.
const SHADE: Color = Color::hex(0x000000, 0.16);
const SHELF_LIT: (Color, Color) = (Color::hex(0xffffff, 0.08), Color::hex(0xffffff, 0.6));
/// The button to sign in and the same below the pointer, on a dark and on a light background.
const PILL_DARK: (Color, Color) = (Color::hex(0x7ea8ff, 0.22), Color::hex(0x7ea8ff, 0.42));
const PILL_LIGHT: (Color, Color) = (Color::hex(0x1f5fd0, 0.12), Color::hex(0x1f5fd0, 0.24));
/// Around words without a background.
const OUTLINE: Color = Color::hex(0x0a1226, 0.6);
const TEXT: Color = Color::hex(0xf2f5ff, 1.0);
const SOFT: Color = Color::hex(0xc3cfee, 1.0);
const BUTTON: Color = Color::hex(0x3b6cf5, 1.0);
const BUTTON_HOT: Color = Color::hex(0x6194ff, 1.0);

const CROSS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8" stroke="#f2f5ff" stroke-width="1.7" stroke-linecap="round"/></svg>"##;
/// An arrow around a circle.
const AGAIN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M13.2 8a5.2 5.2 0 1 1-1.6-3.8M12.6 1.8v3h-3" fill="none" stroke="#f2f5ff" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// Two sliders.
const SLIDERS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2 5h6.5M12.5 5H14M2 11h1.5M7.5 11H14" fill="none" stroke="#f2f5ff" stroke-width="1.6" stroke-linecap="round"/><circle cx="10.5" cy="5" r="2" fill="none" stroke="#f2f5ff" stroke-width="1.6"/><circle cx="5.5" cy="11" r="2" fill="none" stroke="#f2f5ff" stroke-width="1.6"/></svg>"##;

/// How long the pointer rests on the strip before the card opens, and is gone before it closes. On the screen the user may
/// be after a button below the strip. Somebody who points at "sign in" wants to click it, so that opens sooner.
pub const REST: Duration = Duration::from_millis(350);
pub const LONG_REST: Duration = Duration::from_millis(700);
pub const SHORT_REST: Duration = Duration::from_millis(100);
const LEAVE: Duration = Duration::from_millis(300);
/// How long it rests on something else of the strip before the open card is about that. On the way to the card the pointer
/// may pass by.
const TURN: Duration = Duration::from_millis(250);

/// How often to look whether the taskbar covers the strip.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// Seconds after which the time of the last answer is told.
const OLD: i64 = 10 * 60;

/// The name of what comes in over the network.
const DOWN: &str = "↓";

/// A load, or a limit, of everything.
const FULL: &str = "100%";

/// What a number means for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Plain,
    Good,
    Low,
    Out,
    /// Nothing to tell yet.
    Quiet,
    /// Can be clicked.
    Link,
}

impl Tone {
    /// `percent` in use.
    fn load(percent: f64) -> Self {
        match percent {
            p if p >= 95.0 => Self::Out,
            p if p >= 85.0 => Self::Low,
            _ => Self::Plain,
        }
    }

    /// `percent` left.
    fn left(percent: f64) -> Self {
        match percent {
            p if p <= 10.0 => Self::Out,
            p if p <= 25.0 => Self::Low,
            _ => Self::Good,
        }
    }

    fn bar(self) -> Color {
        match self {
            Self::Good => Color::hex(0x5fd47a, 1.0),
            Self::Low => Color::hex(0xffb43a, 1.0),
            Self::Out => Color::hex(0xff7587, 1.0),
            _ => Color::hex(0x7ea8ff, 1.0),
        }
    }

    /// On a light taskbar.
    fn dark_text(self) -> Color {
        match self {
            Self::Plain => Color::hex(0x1b1f2a, 1.0),
            Self::Good => Color::hex(0x17702f, 1.0),
            Self::Low => Color::hex(0x8f5200, 1.0),
            Self::Out => Color::hex(0xb3261e, 1.0),
            Self::Quiet => Color::hex(0x4d5566, 1.0),
            Self::Link => Color::hex(0x1f5fd0, 1.0),
        }
    }

    fn text(self) -> Color {
        match self {
            Self::Plain => TEXT,
            Self::Good => Color::hex(0x8fe8a3, 1.0),
            Self::Low => Color::hex(0xffcf73, 1.0),
            Self::Out => Color::hex(0xff9aa8, 1.0),
            Self::Quiet => SOFT,
            Self::Link => Color::hex(0xc4d8ff, 1.0),
        }
    }
}

/// What a click does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Only the card: the strip is turned off where it was turned on.
    Close,
    /// Choose what the strip shows.
    Settings,
    SignIn(Tool),
    /// Ask again for what the card is about.
    Refresh,
    /// Show this task in the Notes window, or all of them.
    Work(Option<u64>),
}

/// One value on the strip.
#[derive(Debug, Clone, PartialEq)]
struct Bit {
    label: String,
    value: String,
    /// The value gets at least the room of this one, so that the strip keeps its width from reading to reading.
    room: &'static str,
    tone: Tone,
    click: Option<Part>,
}

impl Bit {
    fn is_button(&self) -> bool {
        matches!(self.click, Some(Part::SignIn(_)))
    }

    fn is_work(&self) -> bool {
        matches!(self.click, Some(Part::Work(_)))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Row {
    /// The first line. Its end has the icons; with `again` also the one that asks the tools again.
    Head {
        title: String,
        again: bool,
    },
    /// `percent` is whole, so that a change too small to see draws nothing.
    Meter {
        label: String,
        percent: u8,
        tone: Tone,
        value: String,
        /// The amounts behind the value, or when a limit starts again.
        more: String,
    },
    Text {
        label: String,
        value: String,
    },
    /// A tool, with a word about its state, or what the two last columns of its limits are.
    Title {
        name: String,
        about: About,
    },
    Button {
        label: String,
        part: Part,
    },
    /// The models that the limits below count.
    Group(String),
    /// The priority of the tasks below, with its color on the server and how many they are.
    Level {
        name: String,
        color: Option<u32>,
        count: usize,
    },
    Task {
        id: u64,
        title: String,
        /// What is new in it, if anything.
        news: String,
        /// The issue it is about, if there is one.
        issue: String,
        status: Label,
    },
    Note(String),
    Divider,
}

#[derive(Debug, Clone, PartialEq)]
enum About {
    State(String),
    Columns(String, String),
}

impl Row {
    fn height(&self) -> f64 {
        match self {
            Self::Head { .. } => HEAD,
            Self::Title { .. } | Self::Level { .. } => TITLE,
            Self::Task { .. } => TASK_ROW,
            Self::Button { .. } => BUTTON_ROW,
            Self::Divider => DIVIDER,
            _ => ROW,
        }
    }

    #[cfg(any(test, debug_assertions))]
    fn words(&self) -> String {
        match self {
            Self::Head { title, .. } => title.clone(),
            Self::Meter { label, value, more, .. } => format!("{label}: {value} {more}").trim_end().to_owned(),
            Self::Text { label, value } => format!("{label}: {value}"),
            Self::Title {
                name,
                about: About::State(state),
            } => format!("{name} ({state})"),
            Self::Title {
                name,
                about: About::Columns(value, more),
            } => format!("{name} | {value} | {more}"),
            Self::Button { label, .. } => format!("[{label}]"),
            Self::Group(name) => format!("{name}:"),
            Self::Level { name, count, .. } => format!("{name} {count}:"),
            Self::Task {
                id,
                title,
                news,
                issue,
                status,
            } => format!("#{id} {title} | {news} | {issue} | {}", status.name),
            Self::Note(text) => text.clone(),
            Self::Divider => "-".into(),
        }
    }
}

/// What the user chose in Settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub items: Vec<VitalsItem>,
    pub layout: VitalsLayout,
    pub place: VitalsPlace,
    pub back: VitalsBack,
}

impl Look {
    /// Shows anything about the computer.
    pub fn machine(&self) -> bool {
        self.items.iter().any(|item| item.is_machine())
    }

    /// A strip for the taskbar has its own layout. Without a taskbar to stand on it is a line.
    fn layout(&self) -> VitalsLayout {
        match self.place {
            VitalsPlace::Taskbar => VitalsLayout::Line,
            _ => self.layout,
        }
    }

    /// Shows a tool.
    pub fn limits(&self) -> bool {
        self.items.iter().any(|item| item.is_limit())
    }

    /// Shows the open tasks.
    pub fn tasks(&self) -> bool {
        self.items.contains(&VitalsItem::Work)
    }
}

/// The taskbar, with the free room on it, in the coordinates of the overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct Shelf {
    pub id: isize,
    /// Where the overlay begins, in screen pixels of the desktop.
    origin: (i32, i32),
    left: f64,
    top: f64,
    height: f64,
    free: Vec<(f64, f64)>,
    light: bool,
}

impl Shelf {
    pub fn new(taskbar: &Taskbar, geometry: &Geometry) -> Self {
        let rect = geometry.rect_to_local(taskbar.rect);
        let x = |x: i32| geometry.to_local(f64::from(x), 0.0).0;
        Self {
            id: taskbar.id,
            origin: (geometry.window.x, geometry.window.y),
            left: rect.x,
            top: rect.y,
            height: rect.height,
            free: (taskbar.free.iter()).map(|&(start, end)| (x(start), x(end))).collect(),
            light: taskbar.light,
        }
    }

    /// `more`: also this far beside it.
    fn holds(&self, point: Point, more: f64) -> bool {
        (self.top - more..self.top + self.height + more).contains(&point.y)
    }

    /// The room for the strip: the one nearest to where the user put it (left end and width), or else the widest.
    fn room(&self, wanted: Option<(f64, f64)>) -> Option<(f64, f64)> {
        let rooms = (self.free.iter())
            .map(|&(start, end)| (start + SHELF_GAP, end - SHELF_GAP))
            .filter(|(start, end)| end - start >= SHELF_LEAST);
        match wanted.map(|(x, width)| x + width / 2.0) {
            Some(x) => rooms.min_by(|a, b| {
                let away = |room: &(f64, f64)| (room.0 - x).max(x - room.1).max(0.0);
                away(a).total_cmp(&away(b))
            }),
            None => rooms.max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0))),
        }
    }

    /// The left end of a strip in `room`. Unless the user put it somewhere, it keeps away from the buttons of the apps,
    /// which come and go: at the left end of the taskbar, or beside the notification area.
    fn stand(&self, room: (f64, f64), width: f64, wanted: Option<(f64, f64)>) -> f64 {
        let first = room.0 - SHELF_GAP <= self.left + 1.0;
        let x = match wanted {
            Some((x, _)) => x,
            None if first => room.0,
            None => room.1 - width,
        };
        x.min(room.1 - width).max(room.0)
    }

    /// Windows shows it in light colors.
    pub fn light(&self) -> bool {
        self.light
    }

    /// Room for something else of this width, as close to `middle` as it gets and beside the strip, which has `taken` its
    /// place (left end and width). Also in pixels of the desktop.
    pub fn spot(&self, middle: f64, width: f64, taken: Option<(f64, f64)>, px: f64) -> Option<(Rect, PhysicalRect)> {
        let mut rooms = self.free.clone();
        if let Some((from, to)) = taken.map(|(x, width)| (x, x + width)) {
            rooms = (rooms.into_iter())
                .flat_map(|(start, end)| [(start, end.min(from)), (start.max(to), end)])
                .collect();
        }
        let x = (rooms.iter())
            .map(|(start, end)| (start + SHELF_GAP, end - SHELF_GAP - width))
            .filter(|(first, last)| last >= first)
            .map(|(first, last)| (middle - width / 2.0).clamp(first, last))
            .min_by(|a, b| {
                (a + width / 2.0 - middle)
                    .abs()
                    .total_cmp(&(b + width / 2.0 - middle).abs())
            })?;
        let area = Rect {
            x,
            y: self.top,
            width,
            height: self.height,
        };
        let place = |css: f64| (css * px).round() as i32;
        let on_desktop = PhysicalRect {
            x: self.origin.0 + place(area.x),
            y: self.origin.1 + place(area.y),
            width: place(width) as u32,
            height: place(self.height) as u32,
        };
        Some((area, on_desktop))
    }
}

/// What there is to tell now.
pub struct Facts<'a> {
    pub lang: Lang,
    pub look: &'a Look,
    /// `None` without a taskbar to stand on.
    pub shelf: Option<&'a Shelf>,
    /// `None` until the first reading.
    pub vitals: Option<&'a Vitals>,
    pub limits: Option<&'a [Limits]>,
    /// The most urgent first. `None` while there are none to show.
    pub tasks: Option<&'a [Brief]>,
    /// Unix seconds.
    pub now: i64,
}

/// The values of the strip, and how many of them are about the computer.
fn bits(facts: &Facts) -> (Vec<Bit>, usize) {
    let lang = facts.lang;
    let mut bits = Vec::new();
    let words = |text: String| Bit {
        label: text,
        value: String::new(),
        room: "",
        tone: Tone::Quiet,
        click: None,
    };
    if facts.look.machine() {
        match facts.vitals {
            Some(vitals) => {
                for item in &facts.look.items {
                    machine_bits(*item, vitals, lang, &mut bits);
                }
            }
            None => bits.push(words(lang.t("vitals.reading"))),
        }
    }
    let machine = bits.len();
    bits.extend(
        facts
            .limits
            .unwrap_or_default()
            .iter()
            .map(|limits| limit_bit(limits, facts.now, lang)),
    );
    if let Some(tasks) = facts.tasks {
        let news = tasks.iter().any(|task| task.fresh || task.unread > 0);
        bits.push(Bit {
            label: lang.t("vitals.items.work"),
            value: tasks.len().to_string(),
            room: "00",
            tone: if news { Tone::Low } else { Tone::Plain },
            click: Some(Part::Work(None)),
        });
    }
    if bits.is_empty() {
        bits.push(words(match facts.limits {
            None if facts.look.limits() => lang.t("vitals.reading"),
            Some(_) if facts.look.limits() => lang.t("vitals.none"),
            _ => "–".into(),
        }));
    }
    (bits, machine)
}

/// Nothing for what this computer does not tell. With several graphics cards the strip has the highest number of them,
/// the card tells which one that is.
fn machine_bits(item: VitalsItem, vitals: &Vitals, lang: Lang, bits: &mut Vec<Bit>) {
    let mut add = |label: String, value: String, room, tone| {
        bits.push(Bit {
            label,
            value,
            room,
            tone,
            click: None,
        });
    };
    let mut load = |label: &str, percent: Option<f64>| {
        if let Some(percent) = percent {
            add(label.into(), format!("{}%", whole(percent)), "00%", Tone::load(percent));
        }
    };
    let gpus = vitals.gpus.iter();
    match item {
        VitalsItem::Cpu => load("CPU", Some(vitals.cpu)),
        VitalsItem::Ram => load("RAM", Some(share(vitals.memory))),
        VitalsItem::Gpu => load("GPU", gpus.map(|gpu| gpu.load).max_by(f64::total_cmp)),
        VitalsItem::Vram => load(
            "VRAM",
            gpus.filter_map(|gpu| gpu.memory).map(share).max_by(f64::total_cmp),
        ),
        VitalsItem::Heat => {
            if let Some(heat) = gpus.filter_map(|gpu| gpu.temperature).max_by(f64::total_cmp) {
                let tone = Tone::load(heat);
                add(lang.t("vitals.heat"), format!("{}°C", heat.round()), "00°C", tone);
            }
        }
        VitalsItem::Fps => {
            if let Some(fps) = vitals.fps {
                let room = if vitals.refresh.is_some_and(|hz| hz < 100) {
                    "00"
                } else {
                    "000"
                };
                add("FPS".into(), frames(fps, vitals.refresh), room, Tone::Plain);
            }
        }
        VitalsItem::Network => {
            add(DOWN.into(), speed(vitals.down, lang), "00.0 MB/s", Tone::Plain);
            add("↑".into(), speed(vitals.up, lang), "00.0 MB/s", Tone::Plain);
        }
        VitalsItem::Claude | VitalsItem::Codex | VitalsItem::Antigravity | VitalsItem::Work => {}
    }
}

/// Gives a value that once was 100% the room for that from then on (`full`: the names of those), so that the strip does
/// not get wider and narrower with the load.
fn keep_room(full: &mut Vec<String>, bits: &mut [Bit]) {
    for bit in bits {
        if bit.value == FULL && !full.contains(&bit.label) {
            full.push(bit.label.clone());
        }
        if full.contains(&bit.label) {
            bit.room = FULL;
        }
    }
}

/// What the strip tells of a tool (see `strip_limit`).
fn limit_bit(limits: &Limits, now: i64, lang: Lang) -> Bit {
    let (value, room, tone, click) = match &limits.state {
        State::Ready { windows, .. } => {
            let shown = strip_limit(windows);
            let left = shown.map_or(100.0, |window| window.left);
            // With nothing left it matters when there is something again.
            let resets = shown
                .and_then(|window| window.resets)
                .filter(|at| left <= 0.0 && *at > now);
            let value = match resets {
                Some(at) => format!("↻ {}", wait(at - now, lang)),
                None => format!("{}%", whole_left(left)),
            };
            (value, "00%", Tone::left(left), None)
        }
        State::SignedOut => (lang.t("vitals.signIn"), "", Tone::Link, Some(Part::SignIn(limits.tool))),
        State::Waiting | State::SigningIn => ("…".to_owned(), "00%", Tone::Quiet, None),
        State::NoPlan => ("API".to_owned(), "", Tone::Quiet, None),
        State::Failed => ("?".to_owned(), "", Tone::Quiet, None),
    };
    Bit {
        label: limits.tool.short_name().to_owned(),
        value,
        room,
        tone,
        click,
    }
}

/// The limit on the strip: the shortest one, so that of 5 hours, or of the week for a plan without it. When one is used up
/// the tool stops whatever the others say, so then it is the one that is back last.
fn strip_limit(windows: &[Window]) -> Option<&Window> {
    main_limits(windows)
        .filter(|window| window.left <= 0.0)
        .max_by_key(|window| window.resets)
        .or_else(|| main_limits(windows).min_by_key(|window| window.minutes))
}

/// The limits that matter for the tool as a whole: one that counts a single model only stops that model. Where each counts
/// a group of models, those of the first group.
fn main_limits(windows: &[Window]) -> impl Iterator<Item = &Window> {
    let main = windows.iter().find(|window| window.model.is_none()).or(windows.first());
    windows
        .iter()
        .filter(move |window| main.is_some_and(|main| main.model == window.model))
}

/// The rows of the card, which is about the tasks alone (`on_tasks`) or about everything else.
fn rows(facts: &Facts, on_tasks: bool) -> Vec<Row> {
    let (about_machine, about_limits) = (facts.look.machine(), facts.look.limits());
    if let Some(tasks) = facts.tasks.filter(|_| on_tasks || !(about_machine || about_limits)) {
        return task_rows(tasks, facts.lang);
    }
    let title = match (about_machine, about_limits) {
        (true, true) => "vitals.title",
        (_, false) => "vitals.machine",
        (false, true) => "vitals.limits",
    };
    let mut rows = vec![Row::Head {
        title: facts.lang.t(title),
        again: facts.limits.is_some_and(|limits| !limits.is_empty()),
    }];
    if about_machine {
        machine_rows(facts, &mut rows);
        if about_limits {
            rows.push(Row::Divider);
        }
    }
    if about_limits {
        limit_rows(facts, &mut rows);
    }
    rows
}

/// All tasks, below the name of their priority.
fn task_rows(tasks: &[Brief], lang: Lang) -> Vec<Row> {
    let mut rows = vec![Row::Head {
        title: lang.t("work.title"),
        again: true,
    }];
    if tasks.is_empty() {
        rows.push(Row::Note(lang.t("work.empty")));
    }
    let mut level = None;
    for task in tasks.iter().take(TASKS) {
        if level != Some(&task.priority) {
            level = Some(&task.priority);
            let name = match task.priority.name.as_str() {
                "" => lang.t("work.other"),
                name => name.to_owned(),
            };
            rows.push(Row::Level {
                name,
                color: color_of(&task.priority),
                count: tasks.iter().filter(|other| other.priority == task.priority).count(),
            });
        }
        rows.push(Row::Task {
            id: task.id,
            title: task.title.clone(),
            news: match task.unread {
                _ if task.fresh => lang.t("work.fresh"),
                0 => String::new(),
                count => lang.tf("work.count", &[("count", &count)]),
            },
            issue: match &task.issues[..] {
                [] => String::new(),
                [one] => format!("#{one}"),
                [first, others @ ..] => format!("#{first} +{}", others.len()),
            },
            status: task.status.clone(),
        });
    }
    if tasks.len() > TASKS {
        rows.push(Row::Note(lang.tf("work.more", &[("count", &(tasks.len() - TASKS))])));
    }
    rows
}

/// The color of a priority or a status on the server.
fn color_of(label: &Label) -> Option<u32> {
    u32::from_str_radix(label.color.as_ref()?.strip_prefix('#')?, 16).ok()
}

/// A sign for a status, which has no room for its name: a ring that fills up, or an arrow for one that is open again.
/// Every server has names of its own, and any other one is an empty ring.
fn sign(status: &Label) -> String {
    let name = status.name.to_lowercase();
    let is = |words: &[&str]| words.iter().any(|word| name.contains(word));
    let color = format!("#{:06x}", color_of(status).map_or(0xc3cfee, bright));
    let ring = r#"<circle cx="8" cy="8" r="6" fill="none"/>"#;
    let shape = if is(&["reopen", "re-open"]) {
        r#"<path d="M13.2 8a5.2 5.2 0 1 1-1.6-3.8M12.6 1.4v3.4h-3.4" fill="none"/>"#.to_owned()
    } else if is(&["review", "test", "verif", "feedback"]) {
        format!(r#"{ring}<path d="M8 8V5a3 3 0 1 1-3 3z" fill="{color}" stroke-width="1"/>"#)
    } else if is(&["progress", "doing", "đang"]) {
        format!(r#"{ring}<path d="M8 5a3 3 0 0 1 0 6z" fill="{color}" stroke-width="1"/>"#)
    } else {
        ring.to_owned()
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><g stroke="{color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{shape}</g></svg>"#
    )
}

/// `color` as light as it has to be on the dark card.
fn bright(color: u32) -> u32 {
    const LEAST: f32 = 130.0;
    let parts = [color >> 16 & 0xff, color >> 8 & 0xff, color & 0xff].map(|part| part as f32);
    let light = 0.299 * parts[0] + 0.587 * parts[1] + 0.114 * parts[2];
    let more = ((LEAST - light) / (255.0 - light).max(1.0)).max(0.0);
    let [r, g, b] = parts.map(|part| (part + (255.0 - part) * more).round() as u32);
    r << 16 | g << 8 | b
}

fn whole(percent: f64) -> u8 {
    percent.round().clamp(0.0, 100.0) as u8
}

/// Never 0 while something is left, and never 100 once something was used.
pub fn whole_left(percent: f64) -> u8 {
    match percent {
        left if left > 0.0 && left < 1.0 => 1,
        left if left > 99.0 && left < 100.0 => 99,
        left => whole(left),
    }
}

fn share((used, total): (u64, u64)) -> f64 {
    100.0 * used as f64 / total.max(1) as f64
}

/// The counter and the clock are read a moment apart, which can add a frame.
fn frames(fps: f64, refresh: Option<u32>) -> String {
    fps.round().min(refresh.map_or(f64::MAX, f64::from)).to_string()
}

fn machine_rows(facts: &Facts, rows: &mut Vec<Row>) {
    let lang = facts.lang;
    let Some(vitals) = facts.vitals else {
        rows.push(Row::Note(lang.t("vitals.reading")));
        return;
    };
    let mut load = |label: String, percent: f64, more: String| {
        rows.push(Row::Meter {
            label,
            percent: whole(percent),
            tone: Tone::load(percent),
            value: format!("{}%", whole(percent)),
            more,
        });
    };
    load("CPU".into(), vitals.cpu, String::new());
    load("RAM".into(), share(vitals.memory), gigabytes(vitals.memory, lang));
    let several = vitals.gpus.len() > 1;
    for gpu in &vitals.gpus {
        let name = if several && !gpu.name.is_empty() {
            &gpu.name
        } else {
            "GPU"
        };
        let warmth = gpu.temperature.map(|t| format!("{}°C", t.round()));
        load(name.to_owned(), gpu.load, warmth.unwrap_or_default());
        if let Some(memory) = gpu.memory {
            load("VRAM".into(), share(memory), gigabytes(memory, lang));
        }
    }
    if let Some(fps) = vitals.fps {
        let (label, shown) = ("FPS".to_owned(), frames(fps, vitals.refresh));
        rows.push(match vitals.refresh {
            Some(hz) => Row::Meter {
                label,
                percent: whole(100.0 * fps / f64::from(hz)),
                tone: Tone::Plain,
                value: shown,
                more: format!("/ {hz} Hz"),
            },
            None => Row::Text { label, value: shown },
        });
    }
    rows.push(Row::Text {
        label: lang.t("vitals.network"),
        value: format!("↓ {}   ↑ {}", speed(vitals.down, lang), speed(vitals.up, lang)),
    });
}

fn limit_rows(facts: &Facts, rows: &mut Vec<Row>) {
    let lang = facts.lang;
    let Some(limits) = facts.limits else {
        rows.push(Row::Note(lang.t("vitals.reading")));
        return;
    };
    if limits.is_empty() {
        rows.push(Row::Note(lang.t("vitals.none")));
    }
    for limits in limits {
        let state = |key| About::State(lang.t(key));
        let name = limits.tool.name().to_owned();
        let about = match &limits.state {
            _ if limits.busy => state("vitals.reading"),
            State::Waiting => state("vitals.reading"),
            State::SignedOut => state("vitals.signedOut"),
            State::SigningIn => state("vitals.signingIn"),
            State::NoPlan => state("vitals.noPlan"),
            State::Failed => state("vitals.failed"),
            State::Ready { at, .. } if facts.now - at > OLD => {
                About::State(lang.tf("vitals.asOf", &[("time", &clock(*at))]))
            }
            State::Ready { .. } => About::Columns(lang.t("vitals.left"), lang.t("vitals.resets")),
        };
        rows.push(Row::Title { name, about });
        match &limits.state {
            State::SignedOut if !limits.busy => rows.push(Row::Button {
                label: lang.tf("vitals.signInTo", &[("tool", &limits.tool.name())]),
                part: Part::SignIn(limits.tool),
            }),
            State::SigningIn => rows.push(Row::Note(lang.t("vitals.signInHint"))),
            State::Failed if !limits.busy => rows.push(Row::Button {
                label: lang.t("vitals.retry"),
                part: Part::Refresh,
            }),
            _ => {}
        }
        let State::Ready { windows, .. } = &limits.state else {
            continue;
        };
        // Where each counts a group of models, the groups stand below each other. A single one needs no name.
        let grouped = windows.iter().all(|window| window.model.is_some());
        let several = windows.iter().any(|window| window.model != windows[0].model);
        let mut group = None;
        for window in windows {
            if !grouped {
                rows.push(limit_row(window, facts.now, lang));
                continue;
            }
            if several && group != window.model.as_ref() {
                group = window.model.as_ref();
                rows.push(Row::Group(group.cloned().unwrap_or_default()));
            }
            let window = Window {
                model: None,
                ..window.clone()
            };
            rows.push(limit_row(&window, facts.now, lang));
        }
    }
}

/// Such as "5 giờ", "Tuần" or "Tuần Opus".
pub fn limit_label(window: &Window, lang: Lang) -> String {
    let length = match (&window.model, window.minutes) {
        (Some(model), WEEK_MINUTES) => return lang.tf("vitals.weekOf", &[("model", model)]),
        (None, WEEK_MINUTES) => return lang.t("vitals.week"),
        (_, minutes) if minutes % (24 * 60) == 0 => lang.tf("vitals.days", &[("n", &(minutes / (24 * 60)))]),
        (_, minutes) => lang.tf("vitals.hours", &[("n", &(minutes.div_ceil(60)))]),
    };
    match &window.model {
        Some(model) => format!("{length} {model}"),
        None => length,
    }
}

fn limit_row(window: &Window, now: i64, lang: Lang) -> Row {
    let label = limit_label(window, lang);
    let percent = whole_left(window.left);
    let resets = window.resets.filter(|at| *at > now);
    Row::Meter {
        label,
        percent,
        tone: Tone::left(window.left),
        value: format!("{percent}%"),
        more: resets.map(|at| wait(at - now, lang)).unwrap_or_default(),
    }
}

/// How long `seconds` are, in at most two units.
pub fn wait(seconds: i64, lang: Lang) -> String {
    let minutes = (seconds + 59) / 60;
    let (hours, rest) = (minutes / 60, minutes % 60);
    if hours >= 48 {
        lang.tf("vitals.inDays", &[("d", &(hours / 24))])
    } else if hours > 0 {
        lang.tf("vitals.inHours", &[("h", &hours), ("m", &format!("{rest:02}"))])
    } else {
        lang.tf("vitals.inMinutes", &[("m", &minutes)])
    }
}

fn clock(at: i64) -> String {
    Timestamp::from_second(at)
        .map(|at| at.to_zoned(TimeZone::system()).strftime("%H:%M").to_string())
        .unwrap_or_default()
}

fn decimal(value: f64, lang: Lang) -> String {
    let text = format!("{value:.1}");
    if lang == Lang::Vi { text.replace('.', ",") } else { text }
}

fn gigabytes((used, total): (u64, u64), lang: Lang) -> String {
    let gb = |bytes: u64| decimal(bytes as f64 / f64::from(1 << 30), lang);
    format!("{}/{} GB", gb(used), gb(total))
}

fn speed(bytes: f64, lang: Lang) -> String {
    let kb = bytes / 1024.0;
    if kb < 1000.0 {
        format!("{} KB/s", kb.round())
    } else {
        format!("{} MB/s", decimal(kb / 1024.0, lang))
    }
}

/// When the card is open: only under a pointer that rests on the strip.
#[derive(Default)]
pub struct Peek {
    open: bool,
    /// Since when the pointer rests on the strip, or is gone from the open card.
    since: Option<Instant>,
    /// It stays closed until the pointer has left the strip.
    spent: bool,
    /// The user is after what lies below the strip, which lets the mouse through until the pointer has left.
    through: bool,
}

impl Peek {
    /// The user closed the card or moved the strip. It stays closed until the pointer has left the strip.
    pub fn close(&mut self) {
        *self = Self {
            spent: true,
            ..Self::default()
        };
    }

    /// The user clicked something below the strip.
    pub fn let_through(&mut self) {
        self.close();
        self.through = true;
    }

    pub fn lets_through(&self) -> bool {
        self.through
    }

    /// `strip`: the pointer is on the strip, which opens after this long. `inside`: on the strip or the open card.
    /// `pressed`: something below the strip is being clicked.
    pub fn update(&mut self, strip: Option<Duration>, inside: bool, pressed: bool, now: Instant) -> bool {
        if self.open {
            if inside {
                self.since = None;
            } else if now.saturating_duration_since(*self.since.get_or_insert(now)) >= LEAVE {
                *self = Self::default();
            }
            return self.open;
        }
        match strip {
            None => *self = Self::default(),
            Some(_) if pressed => (self.spent, self.since) = (true, None),
            Some(_) if self.spent => {}
            Some(rest) => {
                if now.saturating_duration_since(*self.since.get_or_insert(now)) >= rest {
                    (self.open, self.since) = (true, None);
                }
            }
        }
        self.open
    }
}

fn height(rows: &[Row]) -> f64 {
    2.0 * PAD_Y + rows.iter().map(Row::height).sum::<f64>()
}

fn width(rows: &[Row]) -> f64 {
    match rows.iter().any(|row| matches!(row, Row::Task { .. })) {
        true => TASKS_WIDTH,
        false => WIDTH,
    }
}

/// Left, top, right and bottom of a value on the strip.
type Room = (f64, f64, f64, f64);

#[derive(Clone, PartialEq)]
struct DrawnStrip {
    bits: Vec<Bit>,
    machine: usize,
    layout: VitalsLayout,
    back: VitalsBack,
    hot: Option<Part>,
    /// The pointer is on it, or its card is open.
    over: bool,
    /// On the taskbar.
    shelf: Option<OnShelf>,
    px: f64,
}

#[derive(Clone, Copy, PartialEq)]
struct OnShelf {
    height: f64,
    /// The strip leaves out what does not fit into this width.
    room: f64,
    light: bool,
}

/// Where the user dragged the strip, in CSS pixels of the overlay.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
struct Places {
    /// On the screen: left, top, width and height at that time.
    screen: Option<(f64, f64, f64, f64)>,
    /// On the taskbar: left end and width.
    taskbar: Option<(f64, f64)>,
}

/// The strip on the taskbar has a small window of its own.
struct ShelfStrip {
    /// Gone while the graphics device is made again. It goes before the window.
    drawn: Option<(Layer, IDCompositionTarget)>,
    window: StripWindow,
    /// Empty but still there: the window has the mouse while the strip is dragged over the screen.
    held: bool,
    /// When to look next whether the taskbar covers it.
    look: Option<Instant>,
}

/// The title of the task below the pointer, when it is too long for its row.
struct Running {
    id: u64,
    title: String,
    layout: IDWriteTextLayout,
    /// Of the whole title, and where it runs: left end, top of the row and width. In CSS pixels, like the card.
    width: f32,
    room: (f32, f32, f32),
    /// Since when the pointer is on it.
    since: Option<Instant>,
}

pub struct VitalsPanel {
    strip: Layer,
    card: Layer,
    /// Above the card, with nothing but the title that runs, and how many screen pixels that had drifted to the left when
    /// it was drawn last.
    title: Layer,
    running: Option<Running>,
    shift: Option<i32>,
    /// Made when the strip first goes to the taskbar.
    shelf_strip: Option<ShelfStrip>,
    on_shelf: bool,
    path: PathBuf,
    places: Places,
    /// The places as they were saved: a drag that ends on the taskbar leaves the one on the screen alone.
    kept: Places,
    /// Where it is being dragged.
    dragged: Option<VitalsPlace>,
    at: Point,
    shown: bool,
    size: (f64, f64),
    /// The values on the strip that once were 100%, see `keep_room`.
    full: Vec<String>,
    /// What the strip says, and the room of each value on it.
    bits: Vec<Bit>,
    rooms: Vec<Room>,
    open: bool,
    /// The pointer is on the strip.
    over: bool,
    /// The card is about the tasks.
    on_tasks: bool,
    /// Since when the pointer rests on something the open card is not about.
    turning: Option<Instant>,
    card_shown: bool,
    card_at: Point,
    card_wide: f64,
    rows: Vec<Row>,
    hot: Option<Part>,
    /// What was drawn, with the screen pixels per CSS pixel.
    drawn_strip: Option<DrawnStrip>,
    drawn_card: Option<(Vec<Row>, Option<Part>, f64)>,
}

impl VitalsPanel {
    pub fn new(gfx: &Gfx, path: PathBuf) -> Result<Self> {
        let places: Places = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let nowhere = Point { x: 0.0, y: 0.0 };
        let [strip, card, title] = hidden_layers(gfx)?;
        Ok(Self {
            strip,
            card,
            title,
            running: None,
            shift: None,
            shelf_strip: None,
            on_shelf: false,
            path,
            places,
            kept: places,
            dragged: None,
            at: nowhere,
            shown: false,
            size: (0.0, 0.0),
            full: Vec::new(),
            bits: Vec::new(),
            rooms: Vec::new(),
            open: false,
            over: false,
            on_tasks: false,
            turning: None,
            card_shown: false,
            card_at: nowhere,
            card_wide: 0.0,
            rows: Vec::new(),
            hot: None,
            drawn_strip: None,
            drawn_card: None,
        })
    }

    /// Before the graphics device is made again: lets go of the window on the taskbar.
    pub fn release(&mut self) {
        if let Some(shelf) = &mut self.shelf_strip {
            shelf.drawn = None;
        }
    }

    /// The same on a new graphics device.
    pub fn rebuild(&mut self, gfx: &Gfx) -> Result<()> {
        [self.strip, self.card, self.title] = hidden_layers(gfx)?;
        if let Some(shelf) = &mut self.shelf_strip {
            shelf.window.set_visible(false);
            shelf.drawn = Some(gfx.window_layer(shelf.window.hwnd())?);
            shelf.held = false;
        }
        (self.shown, self.card_shown) = (false, false);
        (self.drawn_strip, self.drawn_card) = (None, None);
        Ok(())
    }

    /// Shows `facts`, `None` hides everything. Returns whether anything changed on the screen.
    pub fn place(&mut self, gfx: &Gfx, facts: Option<&Facts>, bounds: &Bounds, px: f64) -> Result<bool> {
        let Some(facts) = facts else {
            self.open = false;
            return Ok(self.hide_card()? | self.hide_strip()?);
        };
        let mut changed = self.place_strip(gfx, facts, bounds, px)?;
        changed |= if self.open {
            self.place_card(gfx, facts, bounds, px)?
        } else {
            self.hide_card()?
        };
        Ok(changed)
    }

    fn place_strip(&mut self, gfx: &Gfx, facts: &Facts, bounds: &Bounds, px: f64) -> Result<bool> {
        let place = self.dragged.unwrap_or(facts.look.place);
        let shelf = facts.shelf.filter(|_| place == VitalsPlace::Taskbar);
        let shelf = shelf.and_then(|shelf| Some((shelf, shelf.room(self.places.taskbar)?)));
        let mut changed = false;
        // The window can go with a taskbar that is gone; the next one gets a new window.
        if self.shelf_strip.as_ref().is_some_and(|strip| !strip.window.alive()) {
            self.shelf_strip = None;
            self.drawn_strip = None;
            self.shown &= !self.on_shelf;
        }
        if self.on_shelf != shelf.is_some() {
            changed = self.hide_strip()?;
            self.on_shelf = shelf.is_some();
            self.drawn_strip = None;
        }
        if let Some((shelf, _)) = shelf {
            let strip = match &mut self.shelf_strip {
                Some(strip) => strip,
                empty => empty.insert(ShelfStrip {
                    drawn: None,
                    window: StripWindow::new()?,
                    held: false,
                    look: None,
                }),
            };
            if strip.drawn.is_none() {
                strip.drawn = Some(gfx.window_layer(strip.window.hwnd())?);
            }
            strip.window.belong_to(shelf.id);
        } else if self.dragged.is_none()
            && let Some(strip) = self.shelf_strip.as_mut().filter(|strip| strip.held)
        {
            strip.held = false;
            strip.window.set_visible(false);
        }

        let (mut bits, machine) = bits(facts);
        keep_room(&mut self.full, &mut bits);
        let next = DrawnStrip {
            bits,
            machine,
            layout: facts.look.layout(),
            back: facts.look.back,
            hot: self.hot.filter(|hot| matches!(hot, Part::SignIn(_))),
            shelf: shelf.map(|(shelf, room)| OnShelf {
                height: shelf.height,
                room: (room.1 - room.0).floor(),
                light: shelf.light,
            }),
            over: self.over || self.open,
            px,
        };
        if self.drawn_strip.as_ref() != Some(&next) {
            let mut fitted = next.clone();
            let laid = lay_strip(gfx, &mut fitted)?;
            let size = |css: f64| (css * px).ceil() as u32;
            let on_shelf = self.shelf_strip.as_mut().filter(|_| self.on_shelf);
            let layer = match on_shelf.and_then(|window| window.drawn.as_mut()) {
                Some((layer, _)) => layer,
                None => &mut self.strip,
            };
            layer.resize(gfx, size(laid.size.0), size(laid.size.1))?;
            layer.draw(|canvas| paint_strip(canvas, &laid, &fitted))?;
            (self.size, self.rooms, self.bits) = (laid.size, laid.rooms, fitted.bits);
            self.drawn_strip = Some(next);
            changed = true;
        }
        let at = match shelf {
            Some((shelf, room)) => Point {
                x: shelf.stand(room, self.size.0, self.places.taskbar),
                y: shelf.top,
            },
            None => {
                let own = self.places.screen.filter(|_| place == VitalsPlace::Custom);
                let at = own.map(|own| match self.dragged {
                    Some(_) => Point { x: own.0, y: own.1 },
                    None => hold(own, self.size, bounds),
                });
                fit(
                    at.unwrap_or_else(|| corner(facts.look, self.size, bounds)),
                    self.size,
                    bounds,
                )
            }
        };
        changed |= at != self.at;
        self.at = at;
        match shelf {
            Some((shelf, _)) => self.show_on(gfx, shelf, px)?,
            None => changed |= self.show_strip(gfx, px)?,
        }
        Ok(changed)
    }

    fn show_strip(&mut self, gfx: &Gfx, px: f64) -> Result<bool> {
        let at = (self.at.x * px, self.at.y * px);
        self.strip.move_to(at.0.round() as f32, at.1.round() as f32)?;
        let changed = !self.shown;
        if !self.shown {
            self.shown = true;
            self.strip.set_visible(true)?;
            gfx.fade_in(&self.strip, FADE_SECONDS)?;
        }
        Ok(changed)
    }

    fn show_on(&mut self, gfx: &Gfx, shelf: &Shelf, px: f64) -> Result<()> {
        let Some(strip) = &mut self.shelf_strip else {
            return Ok(());
        };
        let place = |css: f64| (css * px).round() as i32;
        strip.window.place(PhysicalRect {
            x: shelf.origin.0 + place(self.at.x),
            y: shelf.origin.1 + place(self.at.y),
            width: (self.size.0 * px).ceil() as u32,
            height: place(shelf.height) as u32,
        });
        if !self.shown {
            self.shown = true;
            strip.held = false;
            if let Some((layer, _)) = &mut strip.drawn {
                layer.set_visible(true)?;
                gfx.fade_in(layer, FADE_SECONDS)?;
            }
            strip.window.set_visible(true);
        }
        Ok(())
    }

    /// Returns whether it was there.
    fn hide_strip(&mut self) -> Result<bool> {
        self.over = false;
        if !std::mem::take(&mut self.shown) {
            return Ok(false);
        }
        match self.shelf_strip.as_mut().filter(|_| self.on_shelf) {
            Some(strip) if self.dragged.is_some() => {
                strip.held = true;
                if let Some((layer, _)) = &mut strip.drawn {
                    layer.set_visible(false)?;
                }
            }
            Some(strip) => strip.window.set_visible(false),
            None => self.strip.set_visible(false)?,
        }
        Ok(true)
    }

    /// Windows keeps the strip above the taskbar, its owner. This is for when it does not after all.
    pub fn stay_above(&mut self, now: Instant) {
        let shown = self.on_shelf && self.shown;
        let Some(strip) = self.shelf_strip.as_mut().filter(|_| shown) else {
            return;
        };
        if strip.look.is_none_or(|at| now >= at) {
            strip.look = Some(now + LOOK_AGAIN);
            if strip.window.covered() {
                strip.window.raise();
            }
        }
    }

    fn place_card(&mut self, gfx: &Gfx, facts: &Facts, bounds: &Bounds, px: f64) -> Result<bool> {
        self.rows = rows(facts, self.on_tasks);
        let next = Some((self.rows.clone(), self.hot, px));
        let mut changed = self.drawn_card != next;
        if changed {
            let size = |css: f64| (css * px).ceil() as u32;
            self.card
                .resize(gfx, size(width(&self.rows)), size(height(&self.rows)))?;
            let (rows, hot) = (&self.rows, self.hot);
            let mut running = None;
            self.card.draw(|canvas| {
                running = paint_card(canvas, gfx, rows, hot, px as f32)?;
                Ok(())
            })?;
            if let Some(title) = &mut running {
                // It goes on running when something else on the card changed.
                let before = (self.running.as_ref()).filter(|old| old.id == title.id && old.title == title.title);
                title.since = before.and_then(|old| old.since);
                self.title.resize(gfx, size(f64::from(title.room.2)), size(TASK_ROW))?;
            }
            (self.running, self.shift) = (running, None);
            self.drawn_card = next;
        }
        let wide = width(&self.rows);
        let mut at = beside(self.at, self.size, (wide, height(&self.rows)), bounds);
        if self.card_shown && self.card_wide == wide && (self.card_at.x - at.x).abs() < STILL {
            at.x = self.card_at.x.min(bounds.right - wide).max(bounds.left);
        }
        changed |= at != self.card_at;
        (self.card_at, self.card_wide) = (at, wide);
        let (x, y) = ((at.x * px).round() as f32, (at.y * px).round() as f32);
        self.card.move_to(x, y)?;
        if let Some(Running {
            room: (left, top, _), ..
        }) = self.running
        {
            let whole = |css: f32| (css * px as f32).round();
            self.title.move_to(x + whole(left), y + whole(top))?;
        }
        self.title.set_visible(self.running.is_some())?;
        if !self.card_shown {
            self.card_shown = true;
            // The pets walk right where it opens above the taskbar.
            gfx.bring_to_front(&self.card)?;
            gfx.bring_to_front(&self.title)?;
            self.card.set_visible(true)?;
            gfx.fade_in(&self.card, FADE_SECONDS)?;
            changed = true;
        }
        Ok(self.run(Instant::now())? || changed)
    }

    /// Moves the title below the pointer when it is too long for its row. Returns whether the screen has to change.
    pub fn run(&mut self, now: Instant) -> Result<bool> {
        let (Some((.., px)), Some(title), true) = (&self.drawn_card, &mut self.running, self.card_shown) else {
            return Ok(false);
        };
        let since = *title.since.get_or_insert(now);
        let elapsed = now.saturating_duration_since(since).as_secs_f64() + marquee::PAUSE - SOON;
        let shift = (marquee(title.width, title.room.2, elapsed, SPEED) * px).round() as i32;
        if self.shift == Some(shift) {
            return Ok(false);
        }
        self.title
            .draw(|canvas| paint_running(canvas, title, shift, *px as f32))?;
        self.shift = Some(shift);
        Ok(true)
    }

    fn hide_card(&mut self) -> Result<bool> {
        self.hot = None;
        if !std::mem::take(&mut self.card_shown) {
            return Ok(false);
        }
        self.card.set_visible(false)?;
        self.title.set_visible(false)?;
        if let Some(title) = &mut self.running {
            title.since = None;
        }
        Ok(true)
    }

    /// Opens or closes the card, and lights up what the pointer is on, which may be the strip itself (`over`). Returns
    /// whether to `place` everything again.
    pub fn peek(&mut self, open: bool, over: bool, hot: Option<Part>) -> bool {
        let next = (
            open && self.shown,
            over && self.shown,
            hot.filter(|_| open || self.on_shelf),
        );
        let changed = next != (self.open, self.over, self.hot);
        (self.open, self.over, self.hot) = next;
        changed
    }

    pub fn on_shelf(&self) -> bool {
        self.on_shelf
    }

    /// Left end and width of the strip on the taskbar.
    pub fn on_taskbar(&self) -> Option<(f64, f64)> {
        (self.on_shelf && self.shown).then_some((self.at.x, self.size.0))
    }

    pub fn on_strip(&self, point: Point) -> bool {
        self.shown && within(point, self.at, self.size)
    }

    /// The open card, which lies in front of the pets.
    pub fn on_card(&self, point: Point) -> bool {
        self.card_shown && within(point, self.card_at, (width(&self.rows), height(&self.rows)))
    }

    /// Whether the strip or its open card is there.
    pub fn contains(&self, point: Point) -> bool {
        if self.on_strip(point) {
            return true;
        }
        let height = height(&self.rows);
        // With the gap between the two.
        let top = Point {
            x: self.card_at.x,
            y: self.card_at.y - GAP,
        };
        self.card_shown && within(point, top, (width(&self.rows), height + 2.0 * GAP))
    }

    /// The value of the strip at `point`.
    fn bit(&self, point: Point) -> Option<&Bit> {
        let (x, y) = (point.x - self.at.x, point.y - self.at.y);
        let mut rooms = self.rooms.iter();
        let bit = rooms.position(|room| (room.0..=room.2).contains(&x) && (room.1..=room.3).contains(&y))?;
        self.bits.get(bit)
    }

    /// The card is about the tasks when it opens while the pointer rests on them, and else about everything else.
    /// Returns whether the open card has to change.
    pub fn turn(&mut self, point: Option<Point>, now: Instant) -> bool {
        let bit = point
            .filter(|point| self.on_strip(*point))
            .and_then(|point| self.bit(point));
        let Some(on_tasks) = bit.map(Bit::is_work).filter(|on_tasks| *on_tasks != self.on_tasks) else {
            self.turning = None;
            return false;
        };
        if self.open && now.saturating_duration_since(*self.turning.get_or_insert(now)) < TURN {
            return false;
        }
        (self.turning, self.on_tasks) = (None, on_tasks);
        self.open
    }

    pub fn on_tasks(&self) -> bool {
        self.on_tasks
    }

    /// What a click on `point` does.
    pub fn part(&self, point: Point) -> Option<Part> {
        if self.on_strip(point) {
            return self.bit(point)?.click;
        }
        if !self.on_card(point) {
            return None;
        }
        let mut bottom = self.card_at.y + PAD_Y;
        let row = self.rows.iter().position(|row| {
            bottom += row.height();
            point.y < bottom
        })?;
        match &self.rows[row] {
            Row::Head { again, .. } => {
                let from_end = (self.card_at.x + width(&self.rows) - PAD / 2.0 - point.x) / ICON_ROOM;
                let icon = (from_end >= 0.0).then_some(from_end as usize)?;
                icons(*again).nth(icon).map(|(part, _)| part)
            }
            Row::Button { part, .. } => Some(*part),
            Row::Task { id, .. } => Some(Part::Work(Some(*id))),
            _ => None,
        }
    }

    /// Both in words, with their places.
    #[cfg(debug_assertions)]
    pub fn debug(&self) -> serde_json::Value {
        let strip: Vec<_> = (self.bits.iter())
            .map(|bit| format!("{} {}", bit.label, bit.value).trim_end().to_owned())
            .collect();
        serde_json::json!({
            "shown": self.shown,
            "onTaskbar": self.on_shelf,
            "over": self.over,
            "at": [self.at.x, self.at.y],
            "size": self.size,
            "strip": strip,
            "rooms": self.rooms,
            "card": self.card_shown.then(|| [self.card_at.x, self.card_at.y, width(&self.rows), height(&self.rows)]),
            "rows": self.rows.iter().map(Row::words).collect::<Vec<_>>(),
            "running": self.shift.filter(|_| self.card_shown && self.running.is_some()),
        })
    }

    /// Top left corner of the strip.
    pub fn at(&self) -> Point {
        self.at
    }

    /// Moves the strip to `at` with the pointer at `point`, on the screen or on the taskbar, until `let_go`.
    pub fn drag(&mut self, at: Point, point: Point, bounds: &Bounds, shelf: Option<&Shelf>) {
        let (width, height) = self.size;
        // It takes a real pull to get the strip off the taskbar: on the screen it covers something.
        let more = if self.on_shelf { SHELF_PULL } else { 0.0 };
        if shelf.is_some_and(|shelf| shelf.holds(point, more)) {
            self.places.taskbar = Some((at.x, width));
            self.dragged = Some(VitalsPlace::Taskbar);
            return;
        }
        // Between the two the strip changes its size: it stays below the pointer.
        let under = |at: f64, point: f64, size: f64| at.min(point - size.min(8.0) / 2.0).max(point - size + 4.0);
        let at = Point {
            x: under(at.x, point.x, width),
            y: under(at.y, point.y, height),
        };
        let at = fit(at, self.size, bounds);
        self.places.screen = Some((at.x, at.y, width, height));
        self.dragged = Some(VitalsPlace::Custom);
    }

    /// Keeps the place. Returns which one that is, if the strip was dragged.
    pub fn let_go(&mut self) -> Option<VitalsPlace> {
        let place = self.dragged.take()?;
        let round = f64::round;
        let ((x, y), (width, height)) = ((round(self.at.x), round(self.at.y)), self.size);
        match place {
            VitalsPlace::Taskbar => self.kept.taskbar = Some((x, width)),
            _ => self.kept.screen = Some((x, y, width, height)),
        }
        self.places = self.kept;
        let saved = serde_json::to_vec(&self.places)
            .map_err(|e| e.to_string())
            .and_then(|bytes| write_atomic(&self.path, &bytes).map_err(|e| e.message));
        if let Err(e) = saved {
            log!("Could not save {FILE}: {e}");
        }
        Some(place)
    }
}

/// At the end of the first line of the card, from right to left.
fn icons(again: bool) -> impl Iterator<Item = (Part, &'static str)> {
    [(Part::Close, CROSS), (Part::Settings, SLIDERS), (Part::Refresh, AGAIN)]
        .into_iter()
        .filter(move |(part, _)| again || *part != Part::Refresh)
}

/// For the strip, above it the card, and above that the title that runs.
fn hidden_layers(gfx: &Gfx) -> Result<[Layer; 3]> {
    let mut layers = [gfx.layer(None)?, gfx.layer(None)?, gfx.layer(None)?];
    for layer in &mut layers {
        layer.set_visible(false)?;
    }
    Ok(layers)
}

fn within(point: Point, at: Point, (width, height): (f64, f64)) -> bool {
    (at.x..at.x + width).contains(&point.x) && (at.y..at.y + height).contains(&point.y)
}

/// Keeps a strip of this size inside `bounds`.
fn fit(at: Point, (width, height): (f64, f64), bounds: &Bounds) -> Point {
    Point {
        x: at.x.min(bounds.right - width).max(bounds.left),
        y: at.y.min(bounds.floor - height).max(bounds.top),
    }
}

/// The place the user dragged the strip to, for the size it has now: it grows towards the middle of the screen, away from
/// the window buttons.
fn hold(own: (f64, f64, f64, f64), (width, height): (f64, f64), bounds: &Bounds) -> Point {
    let (x, y, wide, tall) = own;
    let grow = |at: f64, was: f64, now: f64, from: f64, to: f64| {
        if at + was / 2.0 > (from + to) / 2.0 {
            at + was - now
        } else {
            at
        }
    };
    Point {
        x: grow(x, wide, width, bounds.left, bounds.right),
        y: grow(y, tall, height, bounds.top, bounds.floor),
    }
}

/// The place of the strip in the corner the user chose.
fn corner(look: &Look, (width, height): (f64, f64), bounds: &Bounds) -> Point {
    let (left, right) = (bounds.left + FROM_EDGE, bounds.right - FROM_EDGE - width);
    let (top, bottom) = (bounds.top + FROM_EDGE, bounds.floor - FROM_EDGE - height);
    let (x, y) = match look.place {
        VitalsPlace::TopLeft => (left, top),
        VitalsPlace::BottomLeft => (left, bottom),
        VitalsPlace::BottomRight => (right, bottom),
        VitalsPlace::Taskbar | VitalsPlace::TopRight | VitalsPlace::Custom => match look.layout() {
            VitalsLayout::Line => (bounds.right - BUTTONS.0 - width, top),
            VitalsLayout::Column => (right, bounds.top + BUTTONS.1),
        },
    };
    Point { x, y }
}

/// The place of a card of this size: below the strip, or above it where there is no room. From the left edge of the
/// screen to the right one the card moves from the left end of the strip to its right end, so that it always fits.
fn beside(strip: Point, (width, tall): (f64, f64), (wide, height): (f64, f64), bounds: &Bounds) -> Point {
    let way = (bounds.right - bounds.left - width).max(1.0);
    let share = ((strip.x - bounds.left) / way).clamp(0.0, 1.0);
    let below = strip.y + tall + GAP;
    Point {
        x: strip.x + (width - wide) * share,
        y: if below + height <= bounds.floor {
            below
        } else {
            (strip.y - GAP - height).max(bounds.top)
        },
    }
}

/// The strip with its words measured.
struct Laid {
    /// Name and value of each bit, and where they begin in screen pixels.
    words: Vec<[(IDWriteTextLayout, f32, f32); 2]>,
    rooms: Vec<Room>,
    /// Behind the value of a bit that is a button.
    pills: Vec<Option<Room>>,
    /// The thin line between the computer and the tools: left, top, width and height.
    line: Option<(f64, f64, f64, f64)>,
    size: (f64, f64),
}

/// A bit with its words measured, in CSS pixels.
struct Measured {
    label: IDWriteTextLayout,
    label_width: f64,
    value: IDWriteTextLayout,
    value_width: f64,
    /// The air on both sides of the words of a button, 0 for others.
    pad: f64,
    /// For the value: at least its width with that air.
    room: f64,
}

impl Measured {
    /// The button behind a value whose room ends at `end`, in a row from `y` on. `air`: what the row leaves of `tall`.
    fn pill(&self, end: f64, y: f64, tall: f64, air: f64) -> Option<Room> {
        let height = PILL.min(tall - air);
        let (left, top) = (end - self.value_width - 2.0 * self.pad, y + (tall - height) / 2.0);
        (self.pad > 0.0).then_some((left, top, end, top + height))
    }
}

fn measure(gfx: &Gfx, bits: &[Bit], k: f32) -> Result<Vec<Measured>> {
    let plain = gfx.text_format(FONT * k, 400, LINE * k)?;
    let strong = gfx.text_format(FONT * k, 600, LINE * k)?;
    let css = |width: f32| f64::from(width / k);
    (bits.iter())
        .map(|bit| {
            let (label, label_width, _) = gfx.layout(&bit.label, &plain, f32::MAX)?;
            let (value, value_width, _) = gfx.layout(&bit.value, &strong, f32::MAX)?;
            let (_, room, _) = gfx.layout(bit.room, &strong, f32::MAX)?;
            let pad = if bit.is_button() { PILL_PAD } else { 0.0 };
            let (value_width, room) = (css(value_width), css(room));
            let room = if value_width > room + SLACK { value_width } else { room };
            Ok(Measured {
                label,
                label_width: css(label_width),
                value,
                value_width,
                pad,
                room: room + 2.0 * pad,
            })
        })
        .collect()
}

/// The columns on the taskbar, as ranges of bits: `per` in each, never the computer and a tool in one, and what comes in
/// and goes out over the network in the same.
fn columns(bits: &[Bit], machine: usize, per: usize) -> Vec<Range<usize>> {
    let mut columns: Vec<Range<usize>> = Vec::new();
    for (i, bit) in bits.iter().enumerate() {
        let full = |last: &Range<usize>| last.len() == per || i == machine || bit.label == DOWN;
        match columns.last_mut().filter(|last| !full(last)) {
            Some(last) => last.end = i + 1,
            None => columns.push(i..i + 1),
        }
    }
    columns
}

/// Leaves out the last columns about the computer until the rest fits: the card still tells everything.
fn lay_on_shelf(gfx: &Gfx, strip: &mut DrawnStrip, shelf: OnShelf) -> Result<Laid> {
    let k = strip.px as f32;
    let pixel = |css: f64| (css as f32 * k).round();
    let per = if shelf.height >= 2.0 * SHELF_ROW + 4.0 { 2 } else { 1 };
    let mut measured = measure(gfx, &strip.bits, k)?;
    let (columns, widths) = loop {
        let columns = columns(&strip.bits, strip.machine, per);
        // Room for the longest name and the longest value.
        let widths: Vec<(f64, f64)> = (columns.iter())
            .map(|column| {
                let widest = |of: fn(&Measured) -> f64| measured[column.clone()].iter().map(of).fold(0.0, f64::max);
                let (label, value) = (widest(|bit| bit.label_width), widest(|bit| bit.room));
                (label, if value > 0.0 { SHELF_LABEL_GAP + value } else { 0.0 })
            })
            .collect();
        let gaps = SHELF_COLUMN_GAP * (columns.len() - 1) as f64;
        let width = 2.0 * STRIP_PAD + gaps + widths.iter().map(|(label, value)| label + value).sum::<f64>();
        let last = columns.iter().rfind(|column| column.start < strip.machine);
        let Some(last) = last.filter(|_| width > shelf.room && columns.len() > 1).cloned() else {
            break (columns, widths);
        };
        strip.machine -= last.len();
        strip.bits.drain(last.clone());
        measured.drain(last);
    };
    let (mut words, mut rooms, mut pills) = (Vec::new(), Vec::new(), Vec::new());
    let (mut line, mut x) = (None, STRIP_PAD);
    let mut measured = measured.into_iter();
    for (column, (label, value)) in columns.iter().zip(widths) {
        if column.start > 0 {
            if column.start == strip.machine {
                line = Some((
                    x + SHELF_COLUMN_GAP / 2.0,
                    shelf.height * 0.28,
                    1.0,
                    shelf.height * 0.44,
                ));
            }
            x += SHELF_COLUMN_GAP;
        }
        let end = x + label + value;
        let mut y = (shelf.height - SHELF_ROW * column.len() as f64) / 2.0;
        for bit in measured.by_ref().take(column.len()) {
            let top = pixel(y + (SHELF_ROW - f64::from(LINE)) / 2.0);
            // Two buttons below each other keep apart. One alone may be taller than its row.
            pills.push(match column.len() {
                1 => bit.pill(end, y - 1.0, SHELF_ROW + 2.0, 0.0),
                _ => bit.pill(end, y, SHELF_ROW, 1.0),
            });
            words.push([
                (bit.label, pixel(x), top),
                (bit.value, pixel(end - bit.pad - bit.value_width), top),
            ]);
            rooms.push((x, y, end, y + SHELF_ROW));
            y += SHELF_ROW;
        }
        x = end;
    }
    Ok(Laid {
        words,
        rooms,
        pills,
        line,
        size: ((x + STRIP_PAD).ceil(), shelf.height),
    })
}

/// May take bits out of `strip` that do not fit on the taskbar.
fn lay_strip(gfx: &Gfx, strip: &mut DrawnStrip) -> Result<Laid> {
    if let Some(shelf) = strip.shelf {
        return lay_on_shelf(gfx, strip, shelf);
    }
    let k = strip.px as f32;
    let pixel = |css: f64| (css as f32 * k).round();
    let column = strip.layout == VitalsLayout::Column;
    // The words with their widths first: in a column all values end at the same place.
    let measured = measure(gfx, &strip.bits, k)?;
    let widest = |of: fn(&Measured) -> f64| measured.iter().map(of).fold(0.0, f64::max);
    let inner = widest(|bit| bit.label_width) + COLUMN_GAP + widest(|bit| bit.room);
    let (mut words, mut rooms, mut pills, mut line) = (Vec::new(), Vec::new(), Vec::new(), None);
    let (mut x, mut y) = (STRIP_PAD, if column { COLUMN_PAD } else { 0.0 });
    let tall = if column { COLUMN_ROW } else { STRIP_HEIGHT };
    for (i, bit) in measured.into_iter().enumerate() {
        let new_group = i > 0 && i == strip.machine;
        let top = pixel(y + (tall - f64::from(LINE)) / 2.0 + if column && new_group { COLUMN_PAD } else { 0.0 });
        if column {
            if new_group {
                line = Some((x, y + COLUMN_PAD / 2.0, inner, 1.0));
                y += COLUMN_PAD;
            }
            let end = x + inner;
            pills.push(bit.pill(end, y, tall, 1.0));
            words.push([
                (bit.label, pixel(x), top),
                (bit.value, pixel(end - bit.pad - bit.value_width), top),
            ]);
            rooms.push((x, y, end, y + tall));
            y += tall;
            continue;
        }
        if new_group {
            line = Some((x + GROUP_GAP / 2.0, 5.0, 1.0, STRIP_HEIGHT - 10.0));
        }
        if i > 0 {
            x += if new_group { GROUP_GAP } else { BIT_GAP };
        }
        let gap = match bit.room {
            0.0 => 0.0,
            _ if bit.pad > 0.0 => VALUE_GAP + PILL_GAP,
            _ => VALUE_GAP,
        };
        let from = x + bit.label_width + gap;
        let end = from + bit.room;
        pills.push(bit.pill(end, 0.0, STRIP_HEIGHT, 4.0));
        words.push([(bit.label, pixel(x), top), (bit.value, pixel(from + bit.pad), top)]);
        rooms.push((x, 0.0, end, STRIP_HEIGHT));
        x = end;
    }
    let size = if column {
        (inner + 2.0 * STRIP_PAD, y + COLUMN_PAD)
    } else {
        (x + STRIP_PAD, STRIP_HEIGHT)
    };
    Ok(Laid {
        words,
        rooms,
        pills,
        line,
        size: (size.0.ceil(), size.1.ceil()),
    })
}

fn rounded(x: f32, y: f32, width: f32, height: f32, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: crate::gfx::rect(x, y, width, height),
        radiusX: radius,
        radiusY: radius,
    }
}

/// A translucent plate with a thin light edge.
fn plate(canvas: &Canvas, (width, height): (f32, f32), radius: f32, back: Color) -> Result<()> {
    let (back, edge) = (canvas.brush(back)?, canvas.brush(EDGE)?);
    canvas.fill_rounded(&rounded(0.0, 0.0, width, height, radius), &back);
    let edge_line = rounded(0.5, 0.5, width - 1.0, height - 1.0, radius - 0.5);
    canvas.stroke_rounded(&edge_line, &edge, 1.0);
    Ok(())
}

fn paint_strip(canvas: &Canvas, laid: &Laid, strip: &DrawnStrip) -> Result<()> {
    let k = strip.px as f32;
    canvas.transform(&scale(k, k));
    let (width, height) = (laid.size.0 as f32, laid.size.1 as f32);
    let radius = if strip.layout == VitalsLayout::Column {
        7.0
    } else {
        height / 2.0
    };
    let light_taskbar = strip.shelf.is_some_and(|shelf| shelf.light);
    let mark = canvas.brush(if light_taskbar { SHADE } else { HOT })?;
    match strip.back {
        // Like a button of the taskbar.
        _ if strip.shelf.is_some() => {
            if strip.over {
                let back = canvas.brush(if light_taskbar { SHELF_LIT.1 } else { SHELF_LIT.0 })?;
                canvas.fill_rounded(&rounded(1.0, 4.0, width - 2.0, height - 8.0, 4.0), &back);
            }
        }
        // Below the pointer it shows that it can be taken hold of.
        VitalsBack::Clear if strip.over => plate(canvas, (width, height), radius, Color::hex(0x0f1930, 0.72))?,
        VitalsBack::Soft if strip.over => plate(canvas, (width, height), radius, CARD_BACK)?,
        VitalsBack::Clear => {}
        VitalsBack::Soft => plate(canvas, (width, height), radius, Color::hex(0x0f1930, 0.72))?,
        VitalsBack::Solid => plate(canvas, (width, height), radius, Color::hex(0x0f1930, 0.96))?,
    }
    let snap = |css: f64| (css as f32 * k).round() / k;
    if let Some((x, y, width, height)) = laid.line {
        let thin = |css: f64| (css as f32 * k).round().max(1.0) / k;
        canvas.fill_rect(snap(x), snap(y), thin(width), thin(height), &mark);
    }
    for (bit, pill) in strip.bits.iter().zip(&laid.pills) {
        let Some((left, top, right, bottom)) = *pill else {
            continue;
        };
        let (x, y) = (snap(left), snap(top));
        let (width, height) = (snap(right) - x, snap(bottom) - y);
        let pill = rounded(x, y, width, height, height / 2.0);
        // Without a background of the strip any picture can lie below.
        if strip.back == VitalsBack::Clear && strip.shelf.is_none() && !strip.over {
            canvas.fill_rounded(&pill, &*canvas.brush(Color::hex(0x0f1930, 0.72))?);
        }
        let (rest, lit) = if light_taskbar { PILL_LIGHT } else { PILL_DARK };
        let hot = strip.hot.is_some() && strip.hot == bit.click;
        canvas.fill_rounded(&pill, &*canvas.brush(if hot { lit } else { rest })?);
    }
    // Words go on whole screen pixels so that they stay sharp.
    canvas.reset();
    if strip.back == VitalsBack::Clear && strip.shelf.is_none() {
        let (outline, step) = (canvas.brush(OUTLINE)?, k.round().max(1.0));
        for (words, x, y) in laid.words.iter().flatten() {
            for (dx, dy) in [(-step, 0.0), (step, 0.0), (0.0, -step), (0.0, step), (step, step)] {
                canvas.text(words, x + dx, y + dy, &outline);
            }
        }
    }
    let color = |tone: Tone| if light_taskbar { tone.dark_text() } else { tone.text() };
    let soft = canvas.brush(color(Tone::Quiet))?;
    for (bit, [label, value]) in strip.bits.iter().zip(&laid.words) {
        canvas.text(&label.0, label.1, label.2, &soft);
        canvas.text(&value.0, value.1, value.2, &*canvas.brush(color(bit.tone))?);
    }
    Ok(())
}

/// Draws the card at `k` screen pixels per CSS pixel. Leaves out the title below the pointer
/// when it is too long, and returns it for `paint_running`.
fn paint_card(canvas: &Canvas, gfx: &Gfx, rows: &[Row], hot: Option<Part>, k: f32) -> Result<Option<Running>> {
    let width = width(rows) as f32;
    let track = canvas.brush(TRACK)?;
    canvas.transform(&scale(k, k));
    plate(canvas, (width, height(rows) as f32), RADIUS, CARD_BACK)?;
    let plain = gfx.text_format(FONT * k, 400, LINE * k)?;
    let strong = gfx.text_format(FONT * k, 600, LINE * k)?;
    let (left, right) = (PAD as f32, width - PAD as f32);
    // Words and icons come last, on whole screen pixels so that they stay sharp.
    let (mut words, mut pictures, mut running) = (Vec::new(), Vec::new(), None);
    // `text` from `x` on (`Start`), up to it (`End`) or around it. Returns the width.
    enum At {
        Start(f32),
        End(f32),
        Middle(f32),
    }
    let mut write = |text: &str, bold: bool, color: Color, at: At, room: f32, y: f32| -> Result<f32> {
        let (layout, size, _) = one_line(gfx, text, if bold { &strong } else { &plain }, room * k)?;
        let x = match at {
            At::Start(x) => x * k,
            At::End(x) => x * k - size,
            At::Middle(x) => x * k - size / 2.0,
        };
        words.push((layout, x.round(), ((y - LINE / 2.0) * k).round(), color));
        Ok(size / k)
    };
    // What stands beside the titles is as wide as the widest, so that they begin and end below each other.
    let (mut number, mut new, mut issues, mut pointed) = (0.0_f32, 0.0_f32, 0.0_f32, None);
    for row in rows {
        let Row::Task {
            id,
            news,
            issue,
            status,
            ..
        } = row
        else {
            continue;
        };
        for (widest, text, format, room) in [
            (&mut number, &format!("#{id}"), &plain, NUMBER),
            (&mut new, news, &strong, NEWS),
            (&mut issues, issue, &plain, ISSUES),
        ] {
            if !text.is_empty() {
                *widest = widest.max(one_line(gfx, text, format, room * k)?.1 / k);
            }
        }
        if hot == Some(Part::Work(Some(*id))) {
            pointed = Some(&status.name);
        }
    }
    let mut top = PAD_Y as f32;
    for row in rows {
        // The middle of the words. A title keeps its air above.
        let middle = top + row.height() as f32 - ROW as f32 / 2.0;
        match row {
            Row::Head { title, again } => {
                let middle = top + (HEAD as f32 - 4.0) / 2.0;
                let mut x = width - (PAD + ICON_ROOM) as f32 / 2.0;
                for (part, icon) in icons(*again) {
                    if hot == Some(part) {
                        canvas.fill_circle(x, middle, 9.0, &*canvas.brush(HOT)?);
                    }
                    pictures.push((icon.to_owned(), x - ICON / 2.0, middle - ICON / 2.0, ICON));
                    x -= ICON_ROOM as f32;
                }
                let end = left + write(title, true, TEXT, At::Start(left), x - left, middle)?;
                // What the sign of the task below the pointer means.
                if let Some(status) = pointed {
                    write(status, false, SOFT, At::Start(end + 8.0), x - end - 8.0, middle)?;
                }
            }
            Row::Meter {
                label,
                percent,
                tone,
                value,
                more,
            } => {
                write(label, false, SOFT, At::Start(left), LABEL as f32, middle)?;
                write(value, true, tone.text(), At::End(PERCENT_END as f32), width, middle)?;
                write(more, false, SOFT, At::End(right), width, middle)?;
                let (x, long, thick) = (BAR.0 as f32, BAR.1 as f32, BAR.2 as f32);
                let y = middle - thick / 2.0;
                let bar = |long: f32| rounded(x, y, long, thick, thick / 2.0);
                let fill = canvas.brush(tone.bar())?;
                canvas.fill_rounded(&bar(long), &track);
                if *percent > 0 {
                    let full = long * f32::from(*percent) / 100.0;
                    canvas.fill_rounded(&bar(full.max(thick)), &fill);
                }
            }
            Row::Text { label, value } => {
                write(label, false, SOFT, At::Start(left), LABEL as f32, middle)?;
                write(value, false, TEXT, At::End(right), width, middle)?;
            }
            Row::Title { name, about } => {
                write(name, true, TEXT, At::Start(left), LABEL as f32 + BAR.1 as f32, middle)?;
                match about {
                    About::State(state) => write(state, false, SOFT, At::End(right), width, middle)?,
                    About::Columns(value, more) => {
                        write(value, false, SOFT, At::End(PERCENT_END as f32), width, middle)?;
                        write(more, false, SOFT, At::End(right), width, middle)?
                    }
                };
            }
            Row::Button { label, part } => {
                let (y, tall) = (top + 3.0, BUTTON_ROW as f32 - 6.0);
                let fill = canvas.brush(if hot == Some(*part) { BUTTON_HOT } else { BUTTON })?;
                canvas.fill_rounded(&rounded(left, y, right - left, tall, 7.0), &fill);
                write(label, true, TEXT, At::Middle(width / 2.0), right - left, y + tall / 2.0)?;
            }
            Row::Level { name, color, count } => {
                let color = color.map_or(SOFT, |color| Color::hex(color, 1.0));
                canvas.fill_circle(left + 4.0, middle, 4.0, &*canvas.brush(color)?);
                write(name, true, TEXT, At::Start(left + 14.0), right - left - 44.0, middle)?;
                write(&count.to_string(), false, SOFT, At::End(right), 30.0, middle)?;
            }
            Row::Task {
                id,
                title,
                news,
                issue,
                status,
            } => {
                let middle = top + TASK_ROW as f32 / 2.0;
                let below = hot == Some(Part::Work(Some(*id)));
                if below {
                    let back = rounded(left - 5.0, top + 0.5, right - left + 10.0, TASK_ROW as f32 - 1.0, 5.0);
                    canvas.fill_rounded(&back, &*canvas.brush(HOT)?);
                }
                write(&format!("#{id}"), false, SOFT, At::Start(left + 14.0), NUMBER, middle)?;
                let from = left + 14.0 + number + 6.0;
                pictures.push((sign(status), right - SIGN, middle - SIGN / 2.0, SIGN));
                let mut end = right - SIGN - 6.0;
                if issues > 0.0 {
                    end -= issues;
                    write(issue, false, SOFT, At::Start(end), ISSUES, middle)?;
                    end -= 8.0;
                }
                if new > 0.0 {
                    end -= new;
                    write(news, true, Tone::Low.text(), At::Start(end), NEWS, middle)?;
                    end -= 8.0;
                }
                let bold = !news.is_empty();
                let (layout, size, _) = gfx.layout(title, if bold { &strong } else { &plain }, f32::MAX)?;
                if below && size > (end - from) * k {
                    running = Some(Running {
                        id: *id,
                        title: title.clone(),
                        layout,
                        width: size / k,
                        room: (from, top, end - from),
                        since: None,
                    });
                } else {
                    write(title, bold, TEXT, At::Start(from), end - from, middle)?;
                }
            }
            Row::Group(name) => _ = write(name, false, TEXT, At::Start(left), right - left, middle)?,
            Row::Note(text) => _ = write(text, false, SOFT, At::Start(left), right - left, middle)?,
            Row::Divider => {
                let y = ((top + DIVIDER as f32 / 2.0) * k).round() / k;
                canvas.fill_rect(left, y, right - left, k.round().max(1.0) / k, &track);
            }
        }
        top += row.height() as f32;
    }
    canvas.reset();
    for (layout, x, y, color) in &words {
        canvas.text(layout, *x, *y, &*canvas.brush(*color)?);
    }
    for (icon, x, y, size) in &pictures {
        canvas.svg(icon, (x * k).round(), (y * k).round(), size * k)?;
    }
    Ok(running)
}

/// Draws the title `shift` pixels further to the left, and after it the same title that follows. The canvas is as large as
/// its room.
fn paint_running(canvas: &Canvas, title: &Running, shift: i32, k: f32) -> Result<()> {
    let ink = canvas.brush(TEXT)?;
    let top = title.room.1;
    // Where the card has the words of the other rows.
    let y = ((top + (TASK_ROW as f32 - LINE) / 2.0) * k).round() - (top * k).round();
    let x = -(shift as f32);
    canvas.text(&title.layout, x, y, &ink);
    canvas.text(&title.layout, x + ((title.width + marquee::GAP) * k).round(), y, &ink);
    Ok(())
}

/// `text` on one line, cut with "…" where it gets longer than `room` pixels, and its width.
fn one_line(gfx: &Gfx, text: &str, format: &IDWriteTextFormat, room: f32) -> Result<(IDWriteTextLayout, f32, f32)> {
    let (layout, ..) = gfx.layout(text, format, room.max(1.0))?;
    let trimming = DWRITE_TRIMMING {
        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
        ..Default::default()
    };
    let mut size = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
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
    use super::*;
    use tinyworld_backend::ai_limits::{SESSION_MINUTES, Tool};
    use tinyworld_backend::vitals::Gpu;
    use tinyworld_backend::work::Label;

    const NOW: i64 = 1_798_300_000;

    fn vitals() -> Vitals {
        Vitals {
            cpu: 23.4,
            memory: (13 << 30, 16 << 30),
            gpus: vec![
                Gpu {
                    name: "Iris Xe".into(),
                    load: 4.0,
                    memory: None,
                    temperature: None,
                },
                Gpu {
                    name: "RTX 3060".into(),
                    load: 92.0,
                    memory: Some((3 << 29, 6 << 30)),
                    temperature: Some(71.6),
                },
            ],
            fps: Some(165.4),
            refresh: Some(165),
            down: 1.25 * 1024.0 * 1024.0,
            up: 80.0 * 1024.0,
        }
    }

    fn window(minutes: u32, left: f64, resets: Option<i64>) -> Window {
        Window {
            minutes,
            model: None,
            left,
            resets,
        }
    }

    fn limits() -> Vec<Limits> {
        let ready = |windows| State::Ready { windows, at: NOW };
        let limits = |tool, state| Limits {
            tool,
            state,
            busy: false,
        };
        vec![
            limits(
                Tool::Claude,
                ready(vec![
                    window(SESSION_MINUTES, 94.0, Some(NOW + 4 * 3600 + 38 * 60)),
                    window(WEEK_MINUTES, 22.0, Some(NOW + 26 * 3600)),
                ]),
            ),
            limits(
                Tool::Codex,
                ready(vec![
                    window(SESSION_MINUTES, 8.0, Some(NOW + 90)),
                    window(WEEK_MINUTES, 98.0, Some(NOW + 6 * 86_400 + 3600)),
                ]),
            ),
        ]
    }

    /// Antigravity with a large plan: two groups of models, each with two limits.
    fn groups() -> Limits {
        let of = |model: &str, minutes, left, resets| Window {
            model: Some(model.into()),
            ..window(minutes, left, resets)
        };
        let windows = vec![
            of("Gemini", SESSION_MINUTES, 62.0, Some(NOW + 50 * 60)),
            of("Gemini", WEEK_MINUTES, 51.0, Some(NOW + 6 * 86_400 + 3600)),
            of("Claude/GPT", SESSION_MINUTES, 0.0, Some(NOW + 3 * 3600)),
            of("Claude/GPT", WEEK_MINUTES, 100.0, None),
        ];
        Limits {
            tool: Tool::Antigravity,
            state: State::Ready { windows, at: NOW },
            busy: false,
        }
    }

    /// Antigravity with a small plan: only a week.
    fn one_group() -> Limits {
        let mut limits = groups();
        if let State::Ready { windows, .. } = &mut limits.state {
            *windows = vec![windows[1].clone()];
        }
        limits
    }

    use VitalsItem::{Antigravity, Claude, Codex, Cpu, Fps, Gpu as Card, Heat, Network, Ram, Vram, Work};

    const BOTH: &[VitalsItem] = &[Cpu, Ram, Card, Fps, Claude, Codex];
    const MACHINE: &[VitalsItem] = &[Cpu];
    const LIMITS: &[VitalsItem] = &[Claude, Codex];

    fn look(items: &[VitalsItem]) -> Look {
        Look {
            items: items.to_vec(),
            layout: VitalsLayout::Line,
            place: VitalsPlace::TopRight,
            back: VitalsBack::Soft,
        }
    }

    type Tools<'a> = Option<&'a [Limits]>;

    fn facts<'a>(look: &'a Look, vitals: Option<&'a Vitals>, limits: Tools<'a>, lang: Lang) -> Facts<'a> {
        Facts {
            lang,
            look,
            shelf: None,
            vitals,
            limits,
            tasks: None,
            now: NOW,
        }
    }

    fn said(items: &[VitalsItem], vitals: Option<&Vitals>, limits: Tools, lang: Lang) -> Vec<String> {
        rows(&facts(&look(items), vitals, limits, lang), false)
            .iter()
            .map(Row::words)
            .collect()
    }

    fn strip(items: &[VitalsItem], vitals: Option<&Vitals>, limits: Tools) -> Vec<String> {
        let (bits, machine) = bits(&facts(&look(items), vitals, limits, Lang::En));
        let said = |bit: &Bit| format!("{} {}", bit.label, bit.value).trim_end().to_owned();
        let mut said: Vec<String> = bits.iter().map(said).collect();
        said.insert(machine, "|".into());
        said
    }

    #[test]
    fn the_strip_tells_the_limit_of_five_hours() {
        let (mut vitals, mut limits) = (vitals(), limits());
        // A limit of one model does not stop the others.
        if let State::Ready { windows, .. } = &mut limits[0].state {
            windows.push(Window {
                model: Some("Opus".into()),
                ..window(WEEK_MINUTES, 0.0, None)
            });
        }
        assert_eq!(
            strip(BOTH, Some(&vitals), Some(&limits)),
            [
                "CPU 23%",
                "RAM 81%",
                "GPU 92%",
                "FPS 165",
                "|",
                "Claude 94%",
                "Codex 8%"
            ]
        );
        // With the week used up, what is left of the 5 hours is of no use.
        let mut week = limits.clone();
        if let State::Ready { windows, .. } = &mut week[0].state {
            windows[1].left = 0.0;
        }
        assert_eq!(strip(LIMITS, None, Some(&week))[1], "Claude ↻ 26h00m");
        if let State::Ready { windows, .. } = &mut limits[0].state {
            windows[0].left = 0.0;
        }
        let used_up = strip(LIMITS, None, Some(&limits));
        assert_eq!(used_up, ["|", "Claude ↻ 4h38m", "Codex 8%"], "when it is back");
        limits[0].state = State::SignedOut;
        limits[1].state = State::Failed;
        assert_eq!(strip(LIMITS, None, Some(&limits)), ["|", "Claude Sign in", "Codex ?"]);
        // Without the tools the strip is about the computer alone, unless there is nothing else to tell.
        assert_eq!(strip(BOTH, None, Some(&[])), ["reading…", "|"]);
        assert_eq!(strip(LIMITS, None, Some(&[])), ["|", "No AI tool found"]);
        assert_eq!(strip(LIMITS, None, None), ["|", "reading…"]);
        // The rest that can be chosen. The first graphics card tells neither its temperature nor its memory.
        assert_eq!(
            strip(&[Heat, Vram, Network], Some(&vitals), None),
            ["Temp 72°C", "VRAM 25%", "↓ 1.2 MB/s", "↑ 80 KB/s", "|"]
        );
        vitals.gpus.clear();
        assert_eq!(strip(&[Heat, Vram], Some(&vitals), None), ["|", "–"]);
    }

    #[test]
    fn a_full_load_leaves_its_room() {
        let (mut vitals, look, mut full) = (vitals(), look(&[Cpu, Ram]), Vec::new());
        let mut rooms = |vitals: &Vitals| {
            let (mut bits, _) = bits(&facts(&look, Some(vitals), None, Lang::En));
            keep_room(&mut full, &mut bits);
            bits.iter().map(|bit| bit.room).collect::<Vec<_>>()
        };
        assert_eq!(rooms(&vitals), ["00%", "00%"]);
        vitals.cpu = 100.0;
        assert_eq!(rooms(&vitals), [FULL, "00%"]);
        vitals.cpu = 7.0;
        assert_eq!(rooms(&vitals), [FULL, "00%"], "the strip stays as wide");
    }

    #[test]
    fn the_card_opens_under_a_resting_pointer_and_closes_after_it() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut peek = Peek::default();
        // Passing by, or clicking what lies below, opens nothing.
        assert!(!peek.update(Some(REST), false, false, at(0)));
        assert!(!peek.update(None, false, false, at(200)));
        assert!(!peek.update(Some(REST), false, false, at(300)));
        assert!(!peek.update(Some(REST), false, true, at(500)));
        assert!(!peek.update(Some(REST), false, false, at(2000)));
        assert!(!peek.update(None, false, false, at(2100)));
        assert!(!peek.update(Some(REST), false, false, at(2200)));
        assert!(peek.update(Some(REST), false, false, at(2550)));
        // Outside for a moment on the way to the card.
        assert!(peek.update(Some(REST), true, true, at(2600)));
        assert!(peek.update(None, false, false, at(2700)));
        assert!(peek.update(None, true, false, at(2900)));
        assert!(peek.update(None, false, false, at(5000)));
        assert!(!peek.update(None, false, false, at(5300)));
        // "Sign in" opens sooner.
        assert!(!peek.update(Some(SHORT_REST), false, false, at(6000)));
        assert!(peek.update(Some(SHORT_REST), false, false, at(6100)));
        // The click went on to what lies below: so does everything else until the pointer has left.
        peek.let_through();
        assert!(!peek.update(Some(REST), true, false, at(16_000)) && peek.lets_through());
        assert!(!peek.update(None, false, false, at(16_010)) && !peek.lets_through());
        // Open, then taken hold of and dragged: closed the whole way, also when it is let go below the pointer.
        assert!(!peek.update(Some(SHORT_REST), false, false, at(16_020)));
        assert!(peek.update(Some(SHORT_REST), false, false, at(16_120)));
        peek.close();
        for ms in [16_130, 16_500, 16_900] {
            assert!(!peek.update(None, true, true, at(ms)));
        }
        // Closed with its button.
        peek.close();
        assert!(!peek.update(Some(REST), false, false, at(17_000)));
        assert!(!peek.update(None, false, false, at(17_100)));
        assert!(!peek.update(Some(REST), false, false, at(17_200)));
        assert!(peek.update(Some(REST), false, false, at(17_550)));
    }

    #[test]
    fn tells_the_load_and_what_is_left() {
        let (vitals, limits) = (vitals(), limits());
        assert_eq!(
            said(BOTH, Some(&vitals), Some(&limits), Lang::Vi),
            [
                "Thông số máy và hạn mức AI",
                "CPU: 23%",
                "RAM: 81% 13,0/16,0 GB",
                "Iris Xe: 4%",
                "RTX 3060: 92% 72°C",
                "VRAM: 25% 1,5/6,0 GB",
                "FPS: 165 / 165 Hz",
                "Mạng: ↓ 1,2 MB/s   ↑ 80 KB/s",
                "-",
                "Claude Code | còn lại | đặt lại sau",
                "5 giờ: 94% 4h38p",
                "Tuần: 22% 26h00p",
                "Codex | còn lại | đặt lại sau",
                "5 giờ: 8% 2 phút",
                "Tuần: 98% 6 ngày",
            ]
        );
        assert_eq!(
            said(MACHINE, Some(&vitals), None, Lang::En)[..3],
            ["Computer load", "CPU: 23%", "RAM: 81% 13.0/16.0 GB"]
        );
    }

    #[test]
    fn a_plan_shows_the_limits_it_has() {
        let of = |limits: Limits| said(&[Antigravity], None, Some(&[limits]), Lang::Vi)[1..].to_vec();
        assert_eq!(
            of(groups()),
            [
                "Antigravity | còn lại | đặt lại sau",
                "Gemini:",
                "5 giờ: 62% 50 phút",
                "Tuần: 51% 6 ngày",
                "Claude/GPT:",
                "5 giờ: 0% 3h00p",
                "Tuần: 100%",
            ]
        );
        assert_eq!(
            of(one_group()),
            ["Antigravity | còn lại | đặt lại sau", "Tuần: 51% 6 ngày"]
        );
        // The strip tells about its own models, whatever is left for the others: the 5 hours, or the week without them.
        for (limits, left) in [(groups(), "Antigravity 62%"), (one_group(), "Antigravity 51%")] {
            assert_eq!(strip(&[Antigravity], None, Some(&[limits])), ["|", left]);
        }
        // A tool with limits for all models names the one that counts a single model.
        let opus = Window {
            model: Some("Opus".into()),
            ..window(WEEK_MINUTES, 3.0, None)
        };
        let windows = vec![window(SESSION_MINUTES, 94.0, None), opus.clone()];
        let claude = Limits {
            tool: Tool::Claude,
            state: State::Ready { windows, at: NOW },
            busy: false,
        };
        assert_eq!(of(claude.clone())[1..], ["5 giờ: 94%", "Tuần Opus: 3%"]);
        assert_eq!(strip(&[Claude], None, Some(&[claude])), ["|", "Claude 94%"]);
        let short = Window {
            minutes: SESSION_MINUTES,
            ..opus
        };
        assert_eq!(limit_label(&short, Lang::Vi), "5 giờ Opus");
    }

    #[test]
    fn a_single_gpu_needs_no_name() {
        let mut vitals = vitals();
        vitals.gpus.remove(0);
        let rows = said(MACHINE, Some(&vitals), None, Lang::En);
        assert_eq!(rows[3], "GPU: 92% 72°C");
    }

    #[test]
    fn tells_why_there_are_no_numbers() {
        let of = |limits: Tools| said(LIMITS, None, limits, Lang::En)[1..].to_vec();
        assert_eq!(of(None), ["reading…"]);
        assert_eq!(of(Some(&[])), ["No AI tool found"]);
        let with = |state, busy| {
            of(Some(&[Limits {
                tool: Tool::Codex,
                state,
                busy,
            }]))
        };
        assert_eq!(with(State::Waiting, true), ["Codex (reading…)"]);
        assert_eq!(
            with(State::SignedOut, false),
            ["Codex (signed out)", "[Sign in to Codex]"]
        );
        assert_eq!(
            with(State::SigningIn, false),
            ["Codex (signing in…)", "Continue in the window that opened"]
        );
        assert_eq!(with(State::NoPlan, false), ["Codex (API key, no limits)"]);
        assert_eq!(with(State::Failed, false), ["Codex (could not read)", "[Try again]"]);
        // An old answer tells its time, and a limit that has started again no longer counts down.
        let old = State::Ready {
            windows: vec![window(SESSION_MINUTES, 50.0, Some(NOW - 1))],
            at: NOW - OLD - 1,
        };
        let rows = with(old, false);
        assert_eq!(rows[0], format!("Codex (at {})", clock(NOW - OLD - 1)));
        assert_eq!(rows[1], "5 hours: 50%");
    }

    #[test]
    fn a_little_left_is_not_nothing() {
        let value = |left| match limit_row(&window(300, left, None), NOW, Lang::En) {
            Row::Meter { value, tone, .. } => (value, tone),
            _ => unreachable!(),
        };
        assert_eq!(value(0.4), ("1%".into(), Tone::Out));
        assert_eq!(value(0.0), ("0%".into(), Tone::Out));
        assert_eq!(value(99.6), ("99%".into(), Tone::Good));
        assert_eq!(value(25.0).1, Tone::Low);
    }

    const SCREEN: Bounds = Bounds {
        left: 0.0,
        right: 1000.0,
        top: 0.0,
        floor: 700.0,
    };

    #[test]
    fn stays_inside_the_screen() {
        let at = |x, y| {
            let at = fit(Point { x, y }, (300.0, 19.0), &SCREEN);
            (at.x, at.y)
        };
        assert_eq!(at(5000.0, 5000.0), (700.0, 700.0 - 19.0));
        assert_eq!(at(-50.0, -50.0), (0.0, 0.0));
        assert_eq!(at(300.0, 100.0), (300.0, 100.0));
    }

    #[test]
    fn each_corner_has_its_place() {
        let at = |place, layout| {
            let look = Look {
                place,
                layout,
                ..look(BOTH)
            };
            let at = corner(&look, (200.0, 100.0), &SCREEN);
            (at.x, at.y)
        };
        use VitalsLayout::{Column, Line};
        assert_eq!(at(VitalsPlace::TopLeft, Line), (6.0, 6.0));
        assert_eq!(at(VitalsPlace::BottomLeft, Column), (6.0, 594.0));
        assert_eq!(at(VitalsPlace::BottomRight, Line), (794.0, 594.0));
        // Away from the window buttons.
        assert_eq!(at(VitalsPlace::TopRight, Line), (500.0, 6.0));
        assert_eq!(at(VitalsPlace::TopRight, Column), (794.0, 44.0));
    }

    #[test]
    fn the_card_hangs_on_the_strip_wherever_that_is() {
        for width in [120.0, 300.0] {
            let at = |x, y| {
                let at = beside(Point { x, y }, (width, STRIP_HEIGHT), (WIDTH, 250.0), &SCREEN);
                (at.x, at.y)
            };
            let (end, below) = (1000.0 - width, STRIP_HEIGHT + GAP);
            assert_eq!(at(0.0, 0.0), (0.0, below));
            assert_eq!(at(end, 0.0), (1000.0 - WIDTH, below));
            assert_eq!(at(end / 2.0, 0.0), ((1000.0 - WIDTH) / 2.0, below));
            assert_eq!(at(0.0, 600.0), (0.0, 600.0 - GAP - 250.0), "above");
        }
    }

    /// A taskbar with the buttons in the middle, below `SCREEN`.
    fn taskbar(free: &[(f64, f64)]) -> Shelf {
        Shelf {
            id: 0,
            origin: (0, 0),
            left: 0.0,
            top: 700.0,
            height: 48.0,
            free: free.to_vec(),
            light: false,
        }
    }

    #[test]
    fn stands_on_the_taskbar_where_it_is_free() {
        let shelf = taskbar(&[(0.0, 400.0), (640.0, 641.0), (700.0, 900.0)]);
        let at = |wanted, width| {
            let room = shelf.room(wanted)?;
            Some(shelf.stand(room, width, wanted))
        };
        assert_eq!(at(None, 150.0), Some(6.0), "the widest room, away from the buttons");
        // Where the user put it, but never on a button.
        assert_eq!(at(Some((200.0, 150.0)), 150.0), Some(200.0));
        assert_eq!(at(Some((350.0, 150.0)), 150.0), Some(244.0));
        assert_eq!(at(Some((-20.0, 150.0)), 150.0), Some(6.0));
        assert_eq!(at(Some((720.0, 150.0)), 150.0), Some(720.0));
        assert_eq!(at(Some((720.0, 150.0)), 180.0), Some(714.0), "more values");
        // Buttons at the left, like on Windows 10: beside the notification area.
        let left = taskbar(&[(500.0, 900.0)]);
        assert_eq!(left.stand(left.room(None).unwrap(), 150.0, None), 744.0);
        assert_eq!(taskbar(&[(500.0, 560.0)]).room(None), None, "full");
        let holds = |y, more| shelf.holds(Point { x: 5.0, y }, more);
        assert!(holds(747.0, 0.0) && !holds(699.0, 0.0) && holds(699.0, 5.0));
    }

    #[test]
    fn a_dragged_strip_grows_away_from_the_edges() {
        let at = |own, size| {
            let at = hold(own, size, &SCREEN);
            (at.x, at.y)
        };
        // The right end stays where it was, so nothing comes to lie on the window buttons.
        assert_eq!(at((600.0, 5.0, 200.0, 19.0), (300.0, 19.0)), (500.0, 5.0));
        assert_eq!(at((600.0, 600.0, 200.0, 19.0), (90.0, 100.0)), (710.0, 519.0));
        assert_eq!(at((100.0, 5.0, 200.0, 19.0), (300.0, 100.0)), (100.0, 5.0));
    }

    #[test]
    fn the_columns_on_the_taskbar_keep_pairs_together() {
        let of = |items, per| {
            let (vitals, limits) = (vitals(), limits());
            let (bits, machine) = bits(&facts(&look(items), Some(&vitals), Some(&limits), Lang::En));
            let names = |column: Range<usize>| bits[column].iter().map(|bit| bit.label.clone()).collect::<Vec<_>>();
            let columns = columns(&bits, machine, per).into_iter().map(names);
            columns.map(|names| names.join(" ")).collect::<Vec<_>>()
        };
        assert_eq!(of(BOTH, 2), ["CPU RAM", "GPU FPS", "Claude Codex"]);
        assert_eq!(of(&[Cpu, Network, Claude], 2), ["CPU", "↓ ↑", "Claude Codex"]);
        assert_eq!(of(&[Cpu, Ram, Claude], 1), ["CPU", "RAM", "Claude", "Codex"]);
    }

    /// Everything the strip does on the taskbar, with a window that is never shown on it.
    #[test]
    fn moves_between_the_taskbar_and_the_screen() -> Result<()> {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, PostMessageW, WM_CLOSE};
        let hwnd = window_for_graphics()?;
        let gfx = Gfx::new(hwnd)?;
        let (vitals, limits) = (vitals(), limits());
        let look = Look {
            place: VitalsPlace::Taskbar,
            ..look(&[Cpu, Ram, Card, Heat, Vram, Fps, Network, Claude, Codex])
        };
        let all = |shelf| Facts {
            shelf,
            ..facts(&look, Some(&vitals), Some(&limits), Lang::En)
        };
        // Far outside the screens, so that nothing flashes up.
        let far = |free: &[(f64, f64)]| Shelf {
            origin: (-20_000, -20_000),
            ..taskbar(free)
        };
        let (wide, narrow) = (far(&[(0.0, 600.0)]), far(&[(0.0, 180.0)]));
        let folder = std::env::temp_dir().join(format!("tinyworld-strip-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let mut panel = VitalsPanel::new(&gfx, folder.join(FILE))?;
        assert!(panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)?);
        assert!(
            !panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)?,
            "nothing changed"
        );
        assert!(panel.on_shelf() && panel.at.y == 700.0 && panel.bits.len() == 10);
        assert!(panel.contains(Point { x: 20.0, y: 720.0 }), "takes the mouse");
        // Less room leaves out the computer first, never the tools.
        assert!(panel.place(&gfx, Some(&all(Some(&narrow))), &SCREEN, 1.0)?);
        assert!(panel.size.0 <= 168.0 && panel.bits.last().unwrap().label == "Codex");
        assert_eq!(panel.bits.len(), 4);

        // Up to the screen and back.
        let (at, point) = (Point { x: 300.0, y: 650.0 }, Point { x: 310.0, y: 655.0 });
        panel.drag(at, point, &SCREEN, Some(&wide));
        assert!(panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)?);
        assert!(!panel.on_shelf() && panel.on_strip(point) && panel.contains(point));
        assert_eq!(panel.let_go(), Some(VitalsPlace::Custom));
        assert_eq!(panel.let_go(), None);
        panel.drag(at, Point { x: 310.0, y: 720.0 }, &SCREEN, Some(&wide));
        assert!(panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)?);
        assert!(panel.on_shelf());
        assert_eq!(panel.let_go(), Some(VitalsPlace::Taskbar));
        // Over the screen and back: the place there stays the one the user chose.
        let chosen = panel.places.screen;
        panel.drag(
            Point { x: 50.0, y: 90.0 },
            Point { x: 60.0, y: 95.0 },
            &SCREEN,
            Some(&wide),
        );
        assert!(panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)? && panel.places.screen != chosen);
        panel.drag(at, Point { x: 310.0, y: 720.0 }, &SCREEN, Some(&wide));
        assert!(panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)?);
        assert_eq!(panel.let_go(), Some(VitalsPlace::Taskbar));
        assert_eq!(panel.places.screen, chosen);
        // The next start finds both places again.
        let next = VitalsPanel::new(&gfx, folder.join(FILE))?;
        assert_eq!(
            (next.places.screen, next.places.taskbar),
            (panel.places.screen, panel.places.taskbar)
        );
        assert!(next.places.screen.is_some() && next.places.taskbar.is_some());

        // Dragged on by the mouse it holds, the empty window stays until the strip is let go.
        let held = |panel: &VitalsPanel| panel.shelf_strip.as_ref().is_some_and(|strip| strip.held);
        panel.drag(at, point, &SCREEN, Some(&wide));
        assert!(panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)?);
        assert!(!panel.on_shelf() && held(&panel));
        panel.dragged = None;
        let on_screen = Look {
            place: VitalsPlace::Custom,
            ..look.clone()
        };
        let facts = Facts {
            look: &on_screen,
            ..all(Some(&wide))
        };
        panel.place(&gfx, Some(&facts), &SCREEN, 1.0)?;
        assert!(!panel.on_shelf() && !held(&panel));

        // Windows took the window away with its taskbar: the next taskbar gets a new one.
        assert!(panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)?);
        let old = panel.shelf_strip.as_ref().unwrap().window.hwnd();
        // SAFETY: closes the window of this test.
        unsafe { PostMessageW(Some(old), WM_CLOSE, WPARAM(0), LPARAM(0))? };
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(5));
            if !panel.shelf_strip.as_ref().unwrap().window.alive() {
                break;
            }
        }
        assert!(panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)?);
        let window = &panel.shelf_strip.as_ref().unwrap().window;
        assert!(panel.on_shelf() && panel.shown && window.alive() && window.hwnd() != old);

        // On a new graphics device, which the window on the taskbar has to be let go for.
        let mut gfx = gfx;
        panel.release();
        gfx.release();
        let gfx = Gfx::new(hwnd)?;
        panel.rebuild(&gfx)?;
        assert!(panel.place(&gfx, Some(&all(Some(&wide))), &SCREEN, 1.0)?);
        assert!(panel.on_shelf() && panel.shown);

        // A taskbar that hides by itself: a line away from the window buttons.
        assert!(panel.place(&gfx, Some(&all(None)), &SCREEN, 1.0)?);
        assert!(!panel.on_shelf() && panel.at.y == FROM_EDGE);
        // There it lights up below the pointer, and with its card open.
        for (open, over) in [(false, true), (true, true), (false, false)] {
            assert!(panel.peek(open, over, None));
            assert!(panel.place(&gfx, Some(&all(None)), &SCREEN, 1.0)?);
            assert_eq!(panel.drawn_strip.as_ref().unwrap().over, over);
            assert_eq!(panel.card_shown, open);
        }
        std::fs::remove_dir_all(folder)?;
        drop((next, panel, gfx));
        // SAFETY: this thread made the window, and it is not used again.
        unsafe { DestroyWindow(hwnd)? };
        Ok(())
    }

    fn window_for_graphics() -> Result<windows::Win32::Foundation::HWND> {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WS_POPUP};
        use windows::core::{PCWSTR, w};
        let (style, name) = (WINDOW_EX_STYLE::default(), PCWSTR::null());
        // SAFETY: a hidden window of a class that comes with Windows; there is no name.
        Ok(unsafe {
            CreateWindowExW(
                style,
                w!("STATIC"),
                name,
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )?
        })
    }

    fn status(name: &str, color: &str) -> Label {
        Label {
            name: name.into(),
            color: Some(color.into()),
        }
    }

    fn tasks() -> Vec<Brief> {
        let task = |id: u64, title: &str, priority: &str, color: &str, unread, fresh, issues: &[u64]| Brief {
            id,
            title: title.into(),
            priority: Label {
                name: priority.into(),
                color: (!color.is_empty()).then(|| color.into()),
            },
            status: status("In progress", "#cc5de8"),
            issues: issues.to_vec(),
            unread,
            fresh,
        };
        vec![
            task(
                12,
                "Nút lưu ở trang đơn hàng bấm hai lần thì tạo hai đơn",
                "Immediate",
                "#f03e3e",
                2,
                false,
                &[88],
            ),
            task(14, "Trang đăng nhập bị lệch", "High", "#ff922b", 0, true, &[91, 92]),
            task(
                13,
                "Thêm cột ngày giao vào bảng xuất Excel",
                "High",
                "#ff922b",
                0,
                false,
                &[],
            ),
            task(9, "Dọn các dòng chữ không còn dùng", "", "", 0, false, &[104]),
        ]
    }

    #[test]
    fn a_sign_tells_how_far_a_task_is() {
        let of = |name| sign(&status(name, "#1a67a3"));
        for (same, other) in [("Open", "To do"), ("In progress", "Đang làm"), ("In review", "Testing")] {
            assert_eq!(of(same), of(other));
        }
        let signs = ["Open", "In progress", "In review", "Reopened"].map(of);
        for (i, sign) in signs.iter().enumerate() {
            assert!(!signs[..i].contains(sign));
        }
        assert_eq!(bright(0xcc5de8), 0xcc5de8);
        assert_eq!(bright(0), 0x828282, "black would not be seen");
    }

    #[test]
    fn the_tasks_stand_below_their_priority_on_a_card_of_their_own() {
        let (tasks, limits) = (tasks(), limits());
        let look = look(&[Claude, Work]);
        let with = |tasks| Facts {
            tasks,
            ..facts(&look, None, Some(&limits), Lang::Vi)
        };
        let words = |facts: &Facts, on_tasks| -> Vec<String> { rows(facts, on_tasks).iter().map(Row::words).collect() };
        let facts = with(Some(&tasks[..]));
        assert_eq!(
            words(&facts, true),
            [
                "Công việc",
                "Immediate 1:",
                "#12 Nút lưu ở trang đơn hàng bấm hai lần thì tạo hai đơn | 2 mới | #88 | In progress",
                "High 2:",
                "#14 Trang đăng nhập bị lệch | Mới | #91 +1 | In progress",
                "#13 Thêm cột ngày giao vào bảng xuất Excel |  |  | In progress",
                "Khác 1:",
                "#9 Dọn các dòng chữ không còn dùng |  | #104 | In progress",
            ]
        );
        assert_eq!(words(&facts, false)[0], "Hạn mức AI");
        let task_bit = |facts: &Facts| bits(facts).0.pop().unwrap();
        assert_eq!(
            (task_bit(&facts).value.as_str(), task_bit(&facts).tone),
            ("4", Tone::Low)
        );
        assert_eq!(task_bit(&with(Some(&tasks[2..]))).tone, Tone::Plain, "nothing new");
        assert_eq!(
            words(&with(Some(&[])), true),
            ["Công việc", "Không có task nào đang mở."]
        );
        // Turned off while its card was open.
        assert_eq!(words(&with(None), true)[0], "Hạn mức AI");
        assert!(!task_bit(&with(None)).is_work());

        let many: Vec<Brief> = (0..TASKS as u64 + 3)
            .map(|id| Brief { id, ..tasks[2].clone() })
            .collect();
        assert_eq!(words(&with(Some(&many)), true).last().unwrap(), "và 3 task nữa");
    }

    #[test]
    fn the_card_follows_a_pointer_that_rests_on_the_tasks() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;
        let hwnd = window_for_graphics()?;
        let gfx = Gfx::new(hwnd)?;
        let (tasks, limits) = (tasks(), limits());
        let mut look = look(&[Claude, Codex, Work]);
        look.place = VitalsPlace::Custom;
        let facts = Facts {
            tasks: Some(&tasks),
            ..facts(&look, None, Some(&limits), Lang::En)
        };
        let mut panel = VitalsPanel::new(&gfx, PathBuf::from("no such folder/vitals.json"))?;
        panel.places.screen = Some((0.0, 0.0, 100.0, STRIP_HEIGHT));
        panel.place(&gfx, Some(&facts), &SCREEN, 1.0)?;
        let on = |x, y| Some(Point { x, y });
        let (claude, work) = (on(panel.rooms[0].0 + 2.0, 9.0), on(panel.rooms[2].0 + 2.0, 9.0));
        assert_eq!(panel.part(work.unwrap()), Some(Part::Work(None)));
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert!(
            !panel.turn(work, at(0)) && panel.on_tasks(),
            "nothing to draw while it is closed"
        );
        panel.peek(true, true, None);
        panel.place(&gfx, Some(&facts), &SCREEN, 1.0)?;

        // The first task is below the head and its priority.
        let task = on(60.0, STRIP_HEIGHT + GAP + PAD_Y + HEAD + TITLE + 5.0).unwrap();
        assert_eq!(panel.part(task), Some(Part::Work(Some(12))));
        assert!(
            panel.contains(Point {
                x: WIDTH + 20.0,
                ..task
            }),
            "it is wider"
        );
        // On the way to the card.
        assert!(!panel.turn(claude, at(1000)) && !panel.turn(claude, at(1200)));
        assert!(!panel.turn(Some(task), at(1210)) && panel.on_tasks());
        // Resting there.
        assert!(!panel.turn(claude, at(2000)) && panel.turn(claude, at(2300)) && !panel.on_tasks());
        assert!(panel.place(&gfx, Some(&facts), &SCREEN, 1.0)?);
        assert_eq!(panel.part(task), None);
        drop((panel, gfx));
        // SAFETY: this thread made the window, and it is not used again.
        unsafe { DestroyWindow(hwnd)? };
        Ok(())
    }

    /// Like the name of a song in the music corner.
    #[test]
    fn a_title_that_is_too_long_runs_below_the_pointer() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;
        let hwnd = window_for_graphics()?;
        let gfx = Gfx::new(hwnd)?;
        let look = Look {
            place: VitalsPlace::Custom,
            ..look(&[Work])
        };
        let mut tasks = tasks();
        tasks[0].title = "Trang chủ".into();
        tasks[2].title = "Thêm cột ngày giao và cột người nhận vào bảng xuất Excel của trang đơn hàng".into();
        let mut panel = VitalsPanel::new(&gfx, PathBuf::from("no such folder/vitals.json"))?;
        panel.places.screen = Some((0.0, 0.0, 100.0, STRIP_HEIGHT));
        panel.on_tasks = true;
        let place = |panel: &mut VitalsPanel, tasks: &[Brief], open, hot| {
            let facts = Facts {
                tasks: Some(tasks),
                ..facts(&look, None, None, Lang::Vi)
            };
            panel.place(&gfx, Some(&facts), &SCREEN, 1.5)?;
            panel.peek(open, open, hot);
            panel.place(&gfx, Some(&facts), &SCREEN, 1.5)
        };
        let on = |id| Some(Part::Work(Some(id)));
        place(&mut panel, &tasks, true, None)?;
        assert!(
            panel.running.is_none() && !panel.run(Instant::now())?,
            "all stand still"
        );
        place(&mut panel, &tasks, true, on(12))?;
        assert!(panel.running.is_none(), "it fits");

        place(&mut panel, &tasks, true, on(13))?;
        let since = |panel: &VitalsPanel| panel.running.as_ref().unwrap().since.unwrap();
        let start = since(&panel);
        let at = |seconds: f64| start + Duration::from_secs_f64(seconds);
        assert!(panel.shift == Some(0) && !panel.run(at(SOON - 0.1))?);
        let later = at(SOON + 2.0);
        assert!(panel.run(later)? && !panel.run(later)?, "drawn once for each place");
        assert_eq!(panel.shift, Some((2.0 * SPEED * 1.5) as i32));
        let row = PAD_Y + HEAD + 2.0 * TITLE + 2.0 * TASK_ROW + 5.0;
        let below = Point {
            x: 100.0,
            y: STRIP_HEIGHT + GAP + row,
        };
        assert_eq!(panel.part(below), on(13), "a click still opens it");

        // Something else on the card changes.
        tasks[0].status = status("New", "#1098ad");
        place(&mut panel, &tasks, true, on(13))?;
        assert_eq!((since(&panel), panel.shift.is_some()), (start, true));
        tasks[2].title.push_str(" và trang kho");
        place(&mut panel, &tasks, true, on(13))?;
        let other = since(&panel);
        assert!(other > start, "another title starts from its beginning");
        // The pointer leaves it and comes back, or the card closes.
        place(&mut panel, &tasks, true, None)?;
        assert!(panel.running.is_none() && !panel.run(at(60.0))?);
        place(&mut panel, &tasks, true, on(13))?;
        let again = since(&panel);
        assert!(again > other);
        place(&mut panel, &tasks, false, None)?;
        assert!(!panel.run(at(60.0))?, "closed");
        place(&mut panel, &tasks, true, on(13))?;
        assert!(since(&panel) > again);

        // Whatever stands beside them, all have the same room.
        let long = tasks[2].title.clone();
        tasks.iter_mut().for_each(|task| task.title = long.clone());
        tasks[3].issues = vec![1234, 5, 6];
        let mut rooms = Vec::new();
        for task in &tasks {
            place(&mut panel, &tasks, true, on(task.id))?;
            let (left, _, width) = panel.running.as_ref().unwrap().room;
            rooms.push((left, width));
        }
        assert_eq!(rooms, [rooms[0]; 4]);
        drop((panel, gfx));
        // SAFETY: this thread made the window, and it is not used again.
        unsafe { DestroyWindow(hwnd)? };
        Ok(())
    }

    /// The numbers change every second, also while the pointer is on a task.
    #[test]
    fn the_strip_and_its_card_stay_still_while_the_numbers_change() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;
        let hwnd = window_for_graphics()?;
        let gfx = Gfx::new(hwnd)?;
        let tasks = tasks();
        for layout in [VitalsLayout::Line, VitalsLayout::Column] {
            let look = Look {
                place: VitalsPlace::Custom,
                layout,
                ..look(&[Cpu, Ram, Work])
            };
            let mut panel = VitalsPanel::new(&gfx, PathBuf::from("no such folder/vitals.json"))?;
            panel.places.screen = Some((SCREEN.right / 2.0, 300.0, 100.0, STRIP_HEIGHT));
            let mut place = |cpu: f64| -> Result<_> {
                let vitals = Vitals { cpu, ..vitals() };
                let facts = Facts {
                    tasks: Some(&tasks),
                    ..facts(&look, Some(&vitals), None, Lang::Vi)
                };
                panel.place(&gfx, Some(&facts), &SCREEN, 1.0)?;
                panel.on_tasks = true;
                panel.peek(true, true, None);
                panel.place(&gfx, Some(&facts), &SCREEN, 1.0)?;
                Ok((panel.rooms.clone(), panel.card_at.x))
            };
            let first = place(10.0)?;
            for cpu in 11..100 {
                assert_eq!(place(f64::from(cpu))?, first, "{cpu}%");
            }
            // The strip needs more room now, but the card is below the pointer.
            let full = place(100.0)?;
            assert!(full.0 != first.0 && full.1 == first.1, "{full:?} after {first:?}");
        }
        drop(gfx);
        // SAFETY: this thread made the window, and it is not used again.
        unsafe { DestroyWindow(hwnd)? };
        Ok(())
    }

    /// Finds everything that can be clicked, and nothing while it is closed.
    #[test]
    fn a_click_finds_its_part() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;
        let hwnd = window_for_graphics()?;
        let gfx = Gfx::new(hwnd)?;
        let mut limits = limits();
        limits[1].state = State::SignedOut;
        let mut look = look(LIMITS);
        look.place = VitalsPlace::Custom;
        let facts = facts(&look, None, Some(&limits), Lang::En);
        let mut panel = VitalsPanel::new(&gfx, PathBuf::from("no such folder/vitals.json"))?;
        panel.places.screen = Some((0.0, 0.0, 100.0, STRIP_HEIGHT));
        assert!(panel.place(&gfx, Some(&facts), &SCREEN, 1.0)?);
        assert!(!panel.place(&gfx, Some(&facts), &SCREEN, 1.0)?, "nothing changed");
        let on = |x, y| Point { x, y };
        let sign_in = on(panel.rooms[1].0 + 2.0, 9.0);
        assert!(panel.on_strip(sign_in) && panel.contains(sign_in));
        assert_eq!(panel.part(sign_in), Some(Part::SignIn(Tool::Codex)));
        assert_eq!(panel.part(on(panel.rooms[0].0 + 2.0, 9.0)), None);

        let row = |i: usize| {
            let above: f64 = rows(&facts, false)[..i].iter().map(Row::height).sum();
            STRIP_HEIGHT + GAP + PAD_Y + above + 5.0
        };
        assert_eq!(panel.part(on(50.0, row(1))), None, "closed");
        assert!(panel.peek(true, false, None));
        assert!(panel.place(&gfx, Some(&facts), &SCREEN, 1.0)?);
        assert!(panel.contains(sign_in) && panel.contains(on(50.0, STRIP_HEIGHT + 1.0)));
        for (i, part) in [Part::Close, Part::Settings, Part::Refresh].into_iter().enumerate() {
            let x = WIDTH - PAD / 2.0 - (i as f64 + 0.5) * ICON_ROOM;
            assert_eq!(panel.part(on(x, row(0))), Some(part));
        }
        assert_eq!(panel.part(on(50.0, row(0))), None);
        assert_eq!(panel.part(on(50.0, row(1))), None, "Claude Code");
        assert_eq!(panel.part(on(50.0, row(4))), None, "Codex");
        assert_eq!(panel.part(on(50.0, row(5))), Some(Part::SignIn(Tool::Codex)));
        assert!(!panel.contains(on(WIDTH + 1.0, row(1))));

        assert!(panel.place(&gfx, None, &SCREEN, 1.0)?);
        assert!(!panel.on_strip(sign_in) && !panel.contains(on(50.0, row(1))));
        drop((panel, gfx));
        // SAFETY: this thread made the window, and it is not used again.
        unsafe { DestroyWindow(hwnd)? };
        Ok(())
    }

    #[test]
    fn a_sign_in_is_a_button_in_its_own_room() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let hwnd = window_for_graphics()?;
        let gfx = Gfx::new(hwnd)?;
        let mut limits = [limits(), vec![groups()]].concat();
        limits[0].state = State::SignedOut;
        limits[1].state = State::SignedOut;
        let look = look(&[Claude, Codex, Antigravity]);
        let shelf = |height| OnShelf {
            height,
            room: 600.0,
            light: false,
        };
        for (layout, shelf) in [
            (VitalsLayout::Line, None),
            (VitalsLayout::Column, None),
            (VitalsLayout::Line, Some(shelf(48.0))),
            (VitalsLayout::Line, Some(shelf(30.0))),
        ] {
            for lang in [Lang::Vi, Lang::En] {
                let (bits, machine) = bits(&facts(&look, None, Some(&limits), lang));
                let mut drawn = DrawnStrip {
                    bits,
                    machine,
                    layout,
                    back: VitalsBack::Soft,
                    hot: None,
                    over: false,
                    shelf,
                    px: 1.0,
                };
                let laid = lay_strip(&gfx, &mut drawn)?;
                let [Some(first), Some(second), None] = laid.pills[..] else {
                    panic!("{:?}", laid.pills);
                };
                assert!(first.2 <= second.0 || first.3 < second.1, "apart: {first:?} {second:?}");
                for (i, pill) in [first, second].into_iter().enumerate() {
                    let (room, [name, words]) = (laid.rooms[i], &laid.words[i]);
                    let end = f64::from(words.1) + PILL_PAD;
                    assert!(pill.0 >= room.0 && pill.2 <= room.2 + 0.01, "{pill:?} in {room:?}");
                    assert!(pill.1 >= 0.0 && pill.3 <= laid.size.1 && pill.2 <= laid.size.0);
                    assert!((pill.0 + PILL_PAD - f64::from(words.1)).abs() <= 1.0 && end < pill.2);
                    assert!(f64::from(name.1) < pill.0, "beside the name");
                }
            }
        }
        drop(gfx);
        // SAFETY: this thread made the window, and it is not used again.
        unsafe { DestroyWindow(hwnd)? };
        Ok(())
    }

    /// Draws both into PNG files to look at: set TINYWORLD_PREVIEW to a folder and run with `--ignored`.
    #[test]
    #[ignore = "writes pictures"]
    fn writes_pictures() -> Result<()> {
        use crate::gfx::Offscreen;
        use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let folder = PathBuf::from(std::env::var("TINYWORLD_PREVIEW")?);
        let hwnd = window_for_graphics()?;
        let gfx = Gfx::new(hwnd)?;
        let (vitals, limits) = (vitals(), limits());
        let mut signed_out = limits.clone();
        signed_out[1].state = State::SignedOut;
        let with = |more: Limits| [limits.clone(), vec![more]].concat();
        let (large, small) = (with(groups()), with(one_group()));
        let mut nobody = large.clone();
        nobody.iter_mut().for_each(|limits| limits.state = State::SignedOut);
        let only = vec![nobody[2].clone()];
        let sign_in = Some(Part::SignIn(Tool::Codex));
        let (mut tasks, on_task) = (tasks(), Some(Part::Work(Some(13))));
        tasks[2].title.push_str(" của trang đơn hàng");
        tasks[3].title.push_str(" ở trang chủ và trang giới thiệu");
        tasks[0].status = status("Reopened", "#ff3300");
        tasks[1].status = status("Open", "#1a67a3");
        tasks[3].status = status("In review", "#00b0f0");
        let with_work: &[VitalsItem] = &[Cpu, Ram, Claude, Codex, Antigravity, Work];
        let column = |items, back| Look {
            layout: VitalsLayout::Column,
            back,
            ..look(items)
        };
        let on_taskbar = |items| Look {
            place: VitalsPlace::Taskbar,
            ..look(items)
        };
        let all = &[Cpu, Ram, Card, Heat, Vram, Fps, Network, Claude, Codex, Antigravity];
        let tools = &[Claude, Codex, Antigravity];
        for (name, look, limits, lang, hot, k) in [
            ("vi-100", look(BOTH), &limits, Lang::Vi, None, 1.0),
            ("out-125", look(BOTH), &signed_out, Lang::Vi, sign_in, 1.25),
            ("en-150", look(BOTH), &limits, Lang::En, Some(Part::Close), 1.5),
            ("limits-200", look(LIMITS), &signed_out, Lang::Vi, None, 2.0),
            ("large-200", look(tools), &large, Lang::Vi, None, 2.0),
            ("small-200", look(tools), &small, Lang::En, None, 2.0),
            ("shelf-three-150", on_taskbar(all), &large, Lang::Vi, None, 1.5),
            (
                "column-100",
                column(all, VitalsBack::Soft),
                &signed_out,
                Lang::Vi,
                sign_in,
                1.0,
            ),
            (
                "clear-125",
                column(BOTH, VitalsBack::Clear),
                &limits,
                Lang::Vi,
                None,
                1.25,
            ),
            (
                "solid-150",
                column(BOTH, VitalsBack::Solid),
                &limits,
                Lang::En,
                None,
                1.5,
            ),
            ("shelf-150", on_taskbar(all), &limits, Lang::Vi, None, 1.5),
            ("shelf-100", on_taskbar(all), &limits, Lang::En, None, 1.0),
            ("shelf-few-125", on_taskbar(BOTH), &signed_out, Lang::Vi, sign_in, 1.25),
            ("shelf-ai-150", on_taskbar(LIMITS), &limits, Lang::Vi, None, 1.5),
            ("shelf-tight-150", on_taskbar(all), &limits, Lang::Vi, None, 1.5),
            ("shelf-light-150", on_taskbar(all), &signed_out, Lang::Vi, sign_in, 1.5),
            ("shelf-low-150", on_taskbar(BOTH), &limits, Lang::Vi, None, 1.5),
            ("shelf-only-150", on_taskbar(&[Antigravity]), &only, Lang::Vi, None, 1.5),
            ("shelf-nobody-150", on_taskbar(tools), &nobody, Lang::Vi, sign_in, 1.5),
            (
                "shelf-light-nobody-150",
                on_taskbar(tools),
                &nobody,
                Lang::En,
                sign_in,
                1.5,
            ),
            ("nobody-150", look(tools), &nobody, Lang::Vi, sign_in, 1.5),
            (
                "shelf-tasks-100",
                on_taskbar(with_work),
                &limits,
                Lang::Vi,
                on_task,
                1.0,
            ),
            ("tasks-150", look(with_work), &limits, Lang::Vi, on_task, 1.5),
            (
                "clear-nobody-150",
                column(tools, VitalsBack::Clear),
                &nobody,
                Lang::Vi,
                None,
                1.5,
            ),
        ] {
            let facts = Facts {
                tasks: look.tasks().then_some(&tasks[..]),
                ..facts(&look, Some(&vitals), Some(limits), lang)
            };
            let (bits, machine) = bits(&facts);
            let shelf = OnShelf {
                height: if name.contains("low") { 30.0 } else { 48.0 },
                room: if name.contains("tight") { 250.0 } else { 600.0 },
                light: name.contains("light"),
            };
            let mut drawn = DrawnStrip {
                bits,
                machine,
                layout: look.layout,
                back: look.back,
                hot,
                over: hot.is_some(),
                shelf: (look.place == VitalsPlace::Taskbar).then_some(shelf),
                px: k,
            };
            let laid = lay_strip(&gfx, &mut drawn)?;
            let rows = rows(&facts, true);
            let size = |css: f64| (css * k).ceil() as u32;
            let save = |part: &str, (width, height): (u32, u32), pixels: Vec<u8>| {
                let file = folder.join(format!("{part}-{name}.png"));
                image::save_buffer(file, &pixels, width, height, image::ColorType::Rgba8)
            };
            let area = (size(laid.size.0), size(laid.size.1));
            let strip = Offscreen::new(area.0, area.1)?.paint(|canvas| paint_strip(canvas, &laid, &drawn))?;
            save("strip", area, strip)?;
            let area = (size(width(&rows)), size(height(&rows)));
            let mut running = None;
            let card = Offscreen::new(area.0, area.1)?.paint(|canvas| {
                running = paint_card(canvas, &gfx, &rows, hot, k as f32)?;
                Ok(())
            })?;
            save("card", area, card)?;
            if let Some(title) = running {
                let area = (size(f64::from(title.room.2)), size(TASK_ROW));
                let shift = (marquee(title.width, title.room.2, 8.0, SPEED) * k).round() as i32;
                let title =
                    Offscreen::new(area.0, area.1)?.paint(|canvas| paint_running(canvas, &title, shift, k as f32))?;
                save("title", area, title)?;
            }
        }
        drop(gfx);
        // SAFETY: this thread made the window, and it is not used again.
        unsafe { DestroyWindow(hwnd)? };
        Ok(())
    }
}
