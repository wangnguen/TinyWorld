//! The menu of the tray icon, drawn by the app in the night colours of its windows. It is a small window of its own on
//! the tray thread (`tray.rs`), because the overlay window may be hidden, on another screen, or below the taskbar. The
//! window takes the focus, so it closes when anything else is clicked, and the arrow keys, Enter and Esc work.
//!
//! The window procedure only records what happened (`take_input`); the loop in `tray.rs` handles it afterwards.

use super::{Action, QUIET, State};
use crate::gfx::{Canvas, Color, Gfx, Layer, scale};
use anyhow::{Result, bail};
use std::cell::RefCell;
use std::sync::Once;
use tinyworld_backend::geometry::PhysicalRect;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{D2D1_ELLIPSE, D2D1_ROUNDED_RECT};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_LBUTTON, VK_LEFT, VK_RBUTTON,
    VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, IDC_ARROW, LoadCursorW, PostMessageW,
    RegisterClassExW, SW_SHOW, SetForegroundWindow, SetTimer, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_KEYDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("TinyWorldTrayMenu");
/// Wakes the loop after an event that Windows sends straight to the window procedure.
const WM_NOTED: u32 = WM_APP + 1;
/// How often an open menu that did not get the focus looks for a click elsewhere.
const WATCH_MS: u32 = 100;

// Sizes in CSS pixels.
const WIDTH: f32 = 232.0;
/// Room around the card for its shadow; a click there counts as a click outside.
const MARGIN: f32 = 14.0;
/// Distance from the tray icon and from the edges of the screen, measured from the card.
const GAP: f32 = 8.0;
const RADIUS: f32 = 12.0;
const PAD: f32 = 6.0;
const HEADER: f32 = 42.0;
const ROW: f32 = 34.0;
const ROW_RADIUS: f32 = 8.0;
/// The Quiet row holds only its name, with the choices right below it.
const QUIET_ROW: f32 = 28.0;
const CHIP: f32 = 26.0;
const CHIP_GAP: f32 = 4.0;
const CHIPS_BELOW: f32 = 6.0;
const DIVIDER: f32 = 9.0;
const ICON: f32 = 16.0;
const ICON_X: f32 = PAD + 10.0;
const TEXT_X: f32 = ICON_X + ICON + 10.0;
const SWITCH: (f32, f32) = (30.0, 18.0);
const FONT: f32 = 13.0;
const LINE: f32 = 18.0;
const CHIP_FONT: f32 = 12.0;
const CHIP_LINE: f32 = 16.0;
const FADE_SECONDS: f32 = 0.1;

/// Height of the card.
const HEIGHT: f32 = HEADER + 5.0 * ROW + QUIET_ROW + CHIP + CHIPS_BELOW + 2.0 * DIVIDER + 2.0 * ROW + PAD;

// The colours of the app's windows (tokens.css).
const CARD_TOP: Color = Color::hex(0x1a2c52, 1.0);
const CARD_BOTTOM: Color = Color::hex(0x0f1930, 1.0);
const EDGE: Color = Color::hex(0x36507f, 1.0);
const DIVIDE: Color = Color::hex(0x26344f, 1.0);
const HOT: Color = Color::hex(0x243d73, 1.0);
const TEXT: Color = Color::hex(0xeef2fd, 1.0);
const MUTED: Color = Color::hex(0x8da3d4, 1.0);
const ACCENT: Color = Color::hex(0x4f86ff, 1.0);
const CHIP_FILL: Color = Color::hex(0x16223d, 1.0);
const OFF: Color = Color::hex(0x2a3d66, 1.0);
const MOON: Color = Color::hex(0xffe08a, 1.0);
const MUTED_HEX: &str = "#8da3d4";
const TEXT_HEX: &str = "#eef2fd";

/// Stars in the header, beside the moon: x, y, radius.
const STARS: [(f32, f32, f32); 6] = [
    (128.0, 14.0, 0.9),
    (146.0, 27.0, 0.7),
    (163.0, 11.0, 1.1),
    (178.0, 24.0, 0.8),
    (189.0, 13.0, 0.7),
    (220.0, 29.0, 0.9),
];

/// The items from top to bottom, for the arrow keys. The choices of Quiet are one step.
const ORDER: [Action; 8] = [
    Action::Fishing,
    Action::Focus,
    Action::Vitals,
    Action::Toggle,
    Action::Pause,
    Action::Quiet(0),
    Action::Settings,
    Action::Quit,
];

#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl Area {
    fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    fn rounded(&self, radius: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: self.x,
                top: self.y,
                right: self.x + self.width,
                bottom: self.y + self.height,
            },
            radiusX: radius,
            radiusY: radius,
        }
    }

    /// The same area with `by` more on every side.
    fn grown(&self, by: f32) -> Self {
        Self {
            x: self.x - by,
            y: self.y - by,
            width: self.width + 2.0 * by,
            height: self.height + 2.0 * by,
        }
    }
}

/// Where every item is on the card. The choices of Quiet share the row by the width of their words (`chips`).
fn areas(chips: [f32; QUIET.len()]) -> Vec<(Action, Area)> {
    let inner = WIDTH - 2.0 * PAD;
    let mut y = HEADER;
    let mut list = Vec::with_capacity(ORDER.len() + QUIET.len());
    let row = |list: &mut Vec<_>, action, y: &mut f32| {
        list.push((
            action,
            Area {
                x: PAD,
                y: *y,
                width: inner,
                height: ROW,
            },
        ));
        *y += ROW;
    };
    row(&mut list, Action::Fishing, &mut y);
    row(&mut list, Action::Focus, &mut y);
    row(&mut list, Action::Vitals, &mut y);
    row(&mut list, Action::Toggle, &mut y);
    row(&mut list, Action::Pause, &mut y);
    y += DIVIDER + QUIET_ROW;
    let free = inner - 2.0 * CHIP_GAP - CHIP_GAP * (QUIET.len() - 1) as f32 - chips.iter().sum::<f32>();
    let mut x = PAD + CHIP_GAP;
    for (i, chip) in chips.into_iter().enumerate() {
        let width = chip + free / QUIET.len() as f32;
        list.push((
            Action::Quiet(i),
            Area {
                x,
                y,
                width,
                height: CHIP,
            },
        ));
        x += width + CHIP_GAP;
    }
    y += CHIP + CHIPS_BELOW + DIVIDER;
    row(&mut list, Action::Settings, &mut y);
    row(&mut list, Action::Quit, &mut y);
    list
}

/// The item the key `vk` leads to from `from`. `quiet` is the choice that is on, where the arrows enter that row.
fn step(from: Option<Action>, vk: u16, quiet: Option<usize>) -> Option<Action> {
    if let Some(Action::Quiet(i)) = from {
        if vk == VK_LEFT.0 {
            return Some(Action::Quiet(i.saturating_sub(1)));
        } else if vk == VK_RIGHT.0 {
            return Some(Action::Quiet((i + 1).min(QUIET.len() - 1)));
        }
    }
    let up = vk == VK_UP.0;
    if !up && vk != VK_DOWN.0 && vk != VK_TAB.0 {
        return from;
    }
    let at = from.and_then(|from| {
        ORDER
            .iter()
            .position(|a| *a == from || matches!((a, from), (Action::Quiet(_), Action::Quiet(_))))
    });
    let next = match (at, up) {
        (None, true) => ORDER.len() - 1,
        (None, false) => 0,
        (Some(i), true) => (i + ORDER.len() - 1) % ORDER.len(),
        (Some(i), false) => (i + 1) % ORDER.len(),
    };
    Some(match ORDER[next] {
        Action::Quiet(_) => Action::Quiet(quiet.unwrap_or(0)),
        action => action,
    })
}

/// Top left corner of the card (screen pixels): centred on the tray icon, above it when the taskbar is at the bottom and
/// below it when it is at the top, always inside the work area.
fn place(icon: PhysicalRect, monitor: PhysicalRect, work: PhysicalRect, size: (i32, i32), gap: i32) -> (i32, i32) {
    let (right, bottom) = (work.x + work.width as i32, work.y + work.height as i32);
    let x = (icon.x + icon.width as i32 / 2 - size.0 / 2)
        .min(right - gap - size.0)
        .max(work.x + gap);
    let low = icon.y + icon.height as i32 / 2 > monitor.y + monitor.height as i32 / 2;
    let y = if low {
        icon.y - gap - size.1
    } else {
        icon.y + icon.height as i32 + gap
    };
    (x, y.min(bottom - gap - size.1).max(work.y + gap))
}

/// What happened to the menu since the last look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    /// The pointer, in pixels of the window.
    Move(i32, i32),
    Leave,
    Click(i32, i32),
    Key(u16),
    /// Another window is in use now, or the user clicked somewhere else.
    Away,
}

thread_local! {
    static INPUT: RefCell<Vec<Input>> = const { RefCell::new(Vec::new()) };
}

pub fn take_input() -> Vec<Input> {
    INPUT.with(|input| std::mem::take(&mut *input.borrow_mut()))
}

fn note(input: Input) {
    INPUT.with(|list| list.borrow_mut().push(input));
}

/// What the menu asks for after an input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    Stay,
    /// The item was chosen. Pause, Quiet and the card are switches, so the menu stays open for them (`closes`).
    Chosen(Action),
    Close,
}

/// Whether the menu goes away once `action` is chosen.
pub fn closes(action: Action) -> bool {
    !matches!(action, Action::Pause | Action::Vitals | Action::Quiet(_))
}

/// The words of the menu, laid out for one screen scale.
struct Words {
    name: IDWriteTextLayout,
    rows: Vec<(Action, IDWriteTextLayout)>,
    quiet: IDWriteTextLayout,
    /// Each choice with its width in CSS pixels.
    chips: Vec<(IDWriteTextLayout, f32)>,
}

impl Words {
    fn new(gfx: &Gfx, state: &State, k: f32) -> Result<Self> {
        let lang = state.lang;
        let plain = gfx.text_format(FONT * k, 400, LINE * k)?;
        let strong = gfx.text_format(FONT * k, 700, LINE * k)?;
        let small = gfx.text_format(CHIP_FONT * k, 400, CHIP_LINE * k)?;
        let row = |action, key| Ok::<_, anyhow::Error>((action, gfx.layout(&lang.t(key), &plain, 1000.0 * k)?.0));
        let chips = QUIET
            .iter()
            .map(|(key, _)| {
                let (layout, width, _) = gfx.layout(&lang.t(key), &small, 1000.0 * k)?;
                Ok((layout, width / k))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            name: gfx.layout("TinyWorld", &strong, 1000.0 * k)?.0,
            rows: vec![
                row(
                    Action::Fishing,
                    if state.fishing {
                        "tray.fishingStop"
                    } else {
                        "tray.fishing"
                    },
                )?,
                row(Action::Focus, if state.focus { "tray.focusStop" } else { "tray.focus" })?,
                row(Action::Vitals, "tray.vitals")?,
                row(Action::Toggle, if state.hidden { "tray.show" } else { "tray.hide" })?,
                row(Action::Pause, "tray.pause")?,
                row(Action::Settings, "tray.settings")?,
                row(Action::Quit, "tray.quit")?,
            ],
            quiet: gfx.layout(&lang.t("tray.quiet"), &plain, 1000.0 * k)?.0,
            chips,
        })
    }

    fn areas(&self) -> Vec<(Action, Area)> {
        areas(std::array::from_fn(|i| self.chips[i].1))
    }
}

/// Line drawing for an item, in the colour `ink`.
fn icon_svg(action: Action, hidden: bool, ink: &str) -> String {
    let eye =
        r#"<path d="M1.8 8S4 3.9 8 3.9 14.2 8 14.2 8 12 12.1 8 12.1 1.8 8 1.8 8z"/><circle cx="8" cy="8" r="1.8"/>"#;
    let body = match action {
        Action::Fishing => r#"<path d="M2.6 13.8 10.6 2.4c2.6 1.3 3 4 2.6 7.4v1.7a1.6 1.6 0 0 1-3.2 0"/>"#.to_owned(),
        Action::Focus => r#"<circle cx="8" cy="9" r="5"/><path d="M8 6.2V9l1.9 1.3M6.4 1.9h3.2"/>"#.to_owned(),
        Action::Vitals => {
            r#"<path d="M2.4 12.4a6.2 6.2 0 1 1 11.2 0"/><path d="M8 10.4l2.8-3.8"/><circle cx="8" cy="10.4" r="1"/>"#.to_owned()
        }
        Action::Toggle if hidden => eye.to_owned(),
        Action::Toggle => format!(r#"{eye}<path d="M3.2 13.2 12.8 2.8"/>"#),
        Action::Pause => r#"<path d="M5.6 3.4v9.2M10.4 3.4v9.2" stroke-width="2"/>"#.to_owned(),
        Action::Quiet(_) => r#"<path d="M13.2 9.7A5.6 5.6 0 1 1 6.3 2.8a4.5 4.5 0 0 0 6.9 6.9z"/>"#.to_owned(),
        Action::Settings => {
            r#"<path d="M2.2 5.2h5.6M12.4 5.2h1.4M2.2 10.8h1.4M8.2 10.8h5.6"/><circle cx="10.1" cy="5.2" r="1.9"/><circle cx="5.9" cy="10.8" r="1.9"/>"#
                .to_owned()
        }
        _ => r#"<path d="M8 2v5.4M4.7 4.1a5.2 5.2 0 1 0 6.6 0"/>"#.to_owned(),
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><g fill="none" stroke="{ink}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">{body}</g></svg>"#
    )
}

/// The app icon drawn for the pixel grid, in the size that fits the scale `k`: width in pixels and RGBA.
fn app_icon(k: f32) -> Option<(u32, Vec<u8>)> {
    let png: &[u8] = if k < 1.5 {
        include_bytes!("../../../../apps/desktop/src-tauri/icons/16x16.png")
    } else if k < 2.0 {
        include_bytes!("../../../../apps/desktop/src-tauri/icons/24x24.png")
    } else {
        include_bytes!("../../../../apps/desktop/src-tauri/icons/32x32.png")
    };
    let image = image::load_from_memory(png).ok()?.into_rgba8();
    Some((image.width(), image.into_raw()))
}

/// Draws the whole window, shadow included. `hot` is the item under the pointer or chosen with the keys.
fn paint(canvas: &Canvas, words: &Words, state: &State, hot: Option<Action>, k: f32) -> Result<()> {
    let zoom = |x: f32, y: f32| scale(k, k) * windows_numerics::Matrix3x2::translation(x, y);
    let card = Area {
        x: MARGIN,
        y: MARGIN,
        width: WIDTH,
        height: HEIGHT,
    };
    canvas.transform(&zoom(0.0, 0.0));
    let shade = canvas.brush(Color::hex(0x02040c, 0.045))?;
    let (edge, hot_fill, divide) = (canvas.brush(EDGE)?, canvas.brush(HOT)?, canvas.brush(DIVIDE)?);
    let (text, muted, accent) = (canvas.brush(TEXT)?, canvas.brush(MUTED)?, canvas.brush(ACCENT)?);
    let (chip_fill, off, moon) = (canvas.brush(CHIP_FILL)?, canvas.brush(OFF)?, canvas.brush(MOON)?);
    let body = canvas.linear(
        (0.0, MARGIN),
        (0.0, MARGIN + HEIGHT),
        &[(0.0, CARD_TOP), (1.0, CARD_BOTTOM)],
    )?;
    // A line of whole screen pixels stays sharp at 125% and 150%.
    let line = k.round().max(1.0) / k;
    unsafe {
        for ring in 1..=8 {
            let by = ring as f32 * 1.5;
            let mut area = card.grown(by);
            area.y += 2.0;
            canvas.dc.FillRoundedRectangle(&area.rounded(RADIUS + by), &shade);
        }
        canvas.dc.FillRoundedRectangle(&card.rounded(RADIUS), &edge);
        canvas
            .dc
            .FillRoundedRectangle(&card.grown(-line).rounded(RADIUS - line), &body);
    }

    // From here on (0, 0) is the corner of the card.
    canvas.transform(&zoom(MARGIN * k, MARGIN * k));
    for (x, y, r) in STARS {
        canvas.fill_circle(x, y, r, &text);
    }
    // A crescent: the moon, and the sky in front of part of it.
    canvas.fill_circle(207.0, 19.0, 7.0, &moon);
    let sky = canvas.linear((0.0, 0.0), (0.0, HEIGHT), &[(0.0, CARD_TOP), (1.0, CARD_BOTTOM)])?;
    canvas.fill_circle(210.4, 16.8, 6.2, &sky);

    let areas = words.areas();
    let top_of = |action| areas.iter().find(|(a, _)| *a == action).map_or(0.0, |(_, a)| a.y);
    let quiet_top = top_of(Action::Quiet(0)) - QUIET_ROW;
    for y in [quiet_top - DIVIDER / 2.0, top_of(Action::Settings) - DIVIDER / 2.0] {
        let y = (y * k).round() / k;
        canvas.fill_rect(PAD + 6.0, y, WIDTH - 2.0 * (PAD + 6.0), line, &divide);
    }
    for (action, area) in &areas {
        let is_hot = hot == Some(*action);
        unsafe {
            if let Action::Quiet(i) = action {
                let radius = CHIP / 2.0;
                let fill = if state.quiet == Some(*i) { &accent } else { &chip_fill };
                canvas.dc.FillRoundedRectangle(
                    &area.rounded(radius),
                    if is_hot || state.quiet == Some(*i) {
                        &accent
                    } else {
                        &edge
                    },
                );
                canvas
                    .dc
                    .FillRoundedRectangle(&area.grown(-line).rounded(radius - line), fill);
            } else if is_hot {
                canvas.dc.FillRoundedRectangle(&area.rounded(ROW_RADIUS), &hot_fill);
            }
        }
        let switch = match action {
            Action::Pause => Some(state.paused),
            Action::Vitals => Some(state.vitals),
            _ => None,
        };
        if let Some(on) = switch {
            let (width, height) = SWITCH;
            let track = Area {
                x: area.x + area.width - 10.0 - width,
                y: area.y + (area.height - height) / 2.0,
                width,
                height,
            };
            let r = height / 2.0;
            let knob = D2D1_ELLIPSE {
                point: crate::gfx::point(if on { track.x + width - r } else { track.x + r }, track.y + r),
                radiusX: r - 2.5,
                radiusY: r - 2.5,
            };
            unsafe {
                canvas
                    .dc
                    .FillRoundedRectangle(&track.rounded(r), if on { &accent } else { &off });
                canvas.dc.FillEllipse(&knob, &text);
            }
        }
    }

    // Words and pictures go on whole screen pixels so that they stay sharp.
    canvas.reset();
    let at = |x: f32, y: f32| (((MARGIN + x) * k).round(), ((MARGIN + y) * k).round());
    if let Some((width, pixels)) = app_icon(k) {
        let (left, top) = at(ICON_X, (HEADER - ICON) / 2.0 - 1.0);
        for (i, px) in pixels.as_chunks::<4>().0.iter().enumerate().filter(|(_, px)| px[3] > 0) {
            let (x, y) = (i as u32 % width, i as u32 / width);
            let brush = canvas.brush(Color::rgba(px[0], px[1], px[2], 1.0))?;
            canvas.fill_rect(left + x as f32, top + y as f32, 1.0, 1.0, &brush);
        }
    }
    let (x, y) = at(TEXT_X, (HEADER - LINE) / 2.0 - 1.0);
    canvas.text(&words.name, x, y, &text);
    let row = |action, layout: &IDWriteTextLayout, top: f32, height: f32, bright: bool| -> Result<()> {
        let (x, y) = at(ICON_X, top + (height - ICON) / 2.0);
        let ink = if bright { TEXT_HEX } else { MUTED_HEX };
        canvas.svg(&icon_svg(action, state.hidden, ink), x, y, ICON * k)?;
        let (x, y) = at(TEXT_X, top + (height - LINE) / 2.0 - 0.5);
        canvas.text(layout, x, y, &text);
        Ok(())
    };
    for (action, layout) in &words.rows {
        if let Some((_, area)) = areas.iter().find(|(a, _)| a == action) {
            row(*action, layout, area.y, area.height, hot == Some(*action))?;
        }
    }
    row(
        Action::Quiet(0),
        &words.quiet,
        quiet_top,
        QUIET_ROW,
        state.quiet.is_some(),
    )?;
    for (action, area) in &areas {
        let Action::Quiet(i) = action else { continue };
        let (layout, width) = &words.chips[*i];
        let (x, y) = at(
            area.x + (area.width - width) / 2.0,
            area.y + (CHIP - CHIP_LINE) / 2.0 - 0.5,
        );
        let bright = state.quiet == Some(*i) || hot == Some(*action);
        canvas.text(layout, x, y, if bright { &text } else { &muted });
    }
    Ok(())
}

/// The menu while it is open. Dropping it closes the window.
pub struct Menu {
    // Dropped before the window it draws on.
    layer: Layer,
    gfx: Gfx,
    window: Window,
    words: Words,
    state: State,
    hot: Option<Action>,
    k: f32,
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Size of the window in pixels at scale `k`.
fn window_size(k: f32) -> (i32, i32) {
    let pixels = |css: f32| ((css + 2.0 * MARGIN) * k).ceil() as i32;
    (pixels(WIDTH), pixels(HEIGHT))
}

impl Menu {
    /// Opens the menu for the tray icon at `icon` (screen pixels).
    pub fn open(icon: PhysicalRect, state: State) -> Result<Self> {
        let centre = (icon.x + icon.width as i32 / 2, icon.y + icon.height as i32 / 2);
        let displays = crate::screens::displays();
        let holds = |r: &PhysicalRect| {
            centre.0 >= r.x && centre.0 < r.x + r.width as i32 && centre.1 >= r.y && centre.1 < r.y + r.height as i32
        };
        let Some(display) = displays.iter().find(|d| holds(&d.monitor)).or(displays.first()) else {
            bail!("no screen for the tray menu");
        };
        let k = display.scale_factor as f32;
        let px = |css: f32| (css * k).round() as i32;
        let (x, y) = place(
            icon,
            display.monitor,
            display.work_area,
            (px(WIDTH), px(HEIGHT)),
            px(GAP),
        );
        let menu = Self::build((x - px(MARGIN), y - px(MARGIN)), k, state)?;
        menu.gfx.fade_in(&menu.layer, FADE_SECONDS)?;
        menu.gfx.commit()?;
        take_input();
        unsafe {
            let _ = ShowWindow(menu.window.0, SW_SHOW);
            let _ = SetForegroundWindow(menu.window.0);
            SetTimer(Some(menu.window.0), 1, WATCH_MS, None);
        }
        Ok(menu)
    }

    /// The window at `corner`, drawn but not shown yet.
    fn build(corner: (i32, i32), k: f32, state: State) -> Result<Self> {
        let (width, height) = window_size(k);
        let window = Window(create(corner, (width, height))?);
        let gfx = Gfx::new(window.0)?;
        let mut layer = gfx.layer(None)?;
        layer.resize(&gfx, width as u32, height as u32)?;
        let words = Words::new(&gfx, &state, k)?;
        let menu = Self {
            layer,
            gfx,
            window,
            words,
            state,
            hot: None,
            k,
        };
        menu.draw()?;
        Ok(menu)
    }

    fn draw(&self) -> Result<()> {
        self.layer
            .draw(|canvas| paint(canvas, &self.words, &self.state, self.hot, self.k))?;
        self.gfx.commit()
    }

    /// Shows the new state of the app while the menu is open.
    pub fn update(&mut self, state: State) -> Result<()> {
        if state == self.state {
            return Ok(());
        }
        self.words = Words::new(&self.gfx, &state, self.k)?;
        self.state = state;
        self.draw()
    }

    fn item_at(&self, x: i32, y: i32) -> Option<Action> {
        let (x, y) = (x as f32 / self.k - MARGIN, y as f32 / self.k - MARGIN);
        self.words
            .areas()
            .into_iter()
            .find(|(_, area)| area.holds(x, y))
            .map(|(action, _)| action)
    }

    fn on_card(&self, x: i32, y: i32) -> bool {
        let (x, y) = (x as f32 / self.k - MARGIN, y as f32 / self.k - MARGIN);
        (0.0..WIDTH).contains(&x) && (0.0..HEIGHT).contains(&y)
    }

    pub fn input(&mut self, input: Input) -> Result<Outcome> {
        let mut hot = self.hot;
        let mut outcome = Outcome::Stay;
        match input {
            Input::Move(x, y) => hot = self.item_at(x, y),
            Input::Leave => hot = None,
            Input::Away => outcome = Outcome::Close,
            Input::Click(x, y) => match self.item_at(x, y) {
                Some(action) => outcome = Outcome::Chosen(action),
                None if !self.on_card(x, y) => outcome = Outcome::Close,
                None => {}
            },
            Input::Key(vk) if vk == VK_ESCAPE.0 => outcome = Outcome::Close,
            Input::Key(vk) if vk == VK_RETURN.0 || vk == VK_SPACE.0 => {
                if let Some(action) = hot {
                    outcome = Outcome::Chosen(action);
                }
            }
            Input::Key(vk) => hot = step(hot, vk, self.state.quiet),
        }
        if hot != self.hot {
            self.hot = hot;
            self.draw()?;
        }
        Ok(outcome)
    }
}

fn create(corner: (i32, i32), size: (i32, i32)) -> Result<HWND> {
    static REGISTER: Once = Once::new();
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let cursor = LoadCursorW(None, IDC_ARROW)?;
        REGISTER.call_once(|| {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                hCursor: cursor,
                lpszClassName: CLASS,
                ..Default::default()
            });
        });
        Ok(CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("TinyWorld"),
            WS_POPUP,
            corner.0,
            corner.1,
            size.0,
            size.1,
            None,
            None,
            Some(instance.into()),
            None,
        )?)
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let spot = || {
        (
            i32::from(lparam.0 as u16 as i16),
            i32::from((lparam.0 >> 16) as u16 as i16),
        )
    };
    match message {
        WM_MOUSEMOVE => {
            let (x, y) = spot();
            note(Input::Move(x, y));
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: `track` is complete and outlives the call.
            unsafe {
                let _ = TrackMouseEvent(&mut track);
            }
        }
        WM_MOUSELEAVE => note(Input::Leave),
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = spot();
            note(Input::Click(x, y));
        }
        WM_KEYDOWN => note(Input::Key(wparam.0 as u16)),
        WM_ACTIVATE if wparam.0 as u32 & 0xffff == WA_INACTIVE => {
            note(Input::Away);
            // SAFETY: posts to the window this procedure belongs to.
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_NOTED, WPARAM(0), LPARAM(0));
            }
        }
        // Without the focus there is no WM_ACTIVATE when the user clicks elsewhere, so look for that click.
        WM_TIMER => unsafe {
            let pressed = |key: u16| GetAsyncKeyState(i32::from(key)) < 0;
            if GetForegroundWindow() != hwnd && (pressed(VK_LBUTTON.0) || pressed(VK_RBUTTON.0)) {
                note(Input::Away);
            }
        },
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Offscreen;
    use tinyworld_backend::i18n::Lang;

    const STATE: State = State {
        lang: Lang::Vi,
        paused: false,
        quiet: None,
        fishing: false,
        focus: false,
        vitals: false,
        hidden: false,
    };

    fn rect(x: i32, y: i32, width: u32, height: u32) -> PhysicalRect {
        PhysicalRect { x, y, width, height }
    }

    #[test]
    fn items_fill_the_card_without_touching_each_other() {
        let list = areas([44.0, 28.0, 60.0]);
        assert_eq!(list.len(), 10);
        for (i, (_, a)) in list.iter().enumerate() {
            assert!(a.x >= PAD && a.x + a.width <= WIDTH - PAD + 0.01, "{a:?}");
            for (_, b) in &list[i + 1..] {
                assert!(a.x + a.width <= b.x || a.y + a.height <= b.y, "{a:?} {b:?}");
            }
        }
        let last = list.last().unwrap().1;
        assert!((last.y + last.height + PAD - HEIGHT).abs() < 0.01);
    }

    #[test]
    fn arrow_keys_walk_every_item_and_treat_quiet_as_one_row() {
        let (down, up) = (VK_DOWN.0, VK_UP.0);
        let mut at = None;
        let mut seen = Vec::new();
        for _ in 0..ORDER.len() {
            at = step(at, down, Some(1));
            seen.push(at.unwrap());
        }
        assert_eq!(seen[5], Action::Quiet(1), "enters at the choice that is on");
        assert_eq!(seen.last(), Some(&Action::Quit));
        assert_eq!(step(at, down, None), Some(Action::Fishing), "wraps around");
        assert_eq!(step(None, up, None), Some(Action::Quit));
        assert_eq!(step(Some(Action::Quiet(2)), down, None), Some(Action::Settings));
        assert_eq!(step(Some(Action::Quiet(1)), VK_RIGHT.0, None), Some(Action::Quiet(2)));
        assert_eq!(step(Some(Action::Quiet(2)), VK_RIGHT.0, None), Some(Action::Quiet(2)));
        assert_eq!(step(Some(Action::Pause), VK_LEFT.0, None), Some(Action::Pause));
    }

    #[test]
    fn opens_beside_the_icon_and_inside_the_work_area() {
        let screen = rect(0, 0, 1920, 1080);
        let size = (232, 300);
        let bottom = rect(0, 0, 1920, 1040);
        // Near the corner it is pushed to the left; the taskbar stays free.
        assert_eq!(place(rect(1850, 1048, 24, 24), screen, bottom, size, 8), (1680, 732));
        // An auto-hidden taskbar takes nothing from the work area, so the icon decides.
        assert_eq!(place(rect(1600, 1048, 24, 24), screen, screen, size, 8), (1496, 740));
        // Taskbar at the top, on a second screen to the left.
        let left = rect(-1920, 0, 1920, 1080);
        let below = rect(-1920, 40, 1920, 1040);
        assert_eq!(place(rect(-200, 8, 24, 24), left, below, size, 8), (-304, 48));
        // Taskbar on the left side.
        let side = rect(60, 0, 1860, 1080);
        assert_eq!(place(rect(18, 1000, 24, 24), screen, side, size, 8), (68, 692));
    }

    #[test]
    fn switches_keep_the_menu_open() {
        assert!(!closes(Action::Pause) && !closes(Action::Vitals) && !closes(Action::Quiet(2)));
        assert!(closes(Action::Settings) && closes(Action::Quit) && closes(Action::Fishing) && closes(Action::Toggle));
    }

    #[test]
    fn chips_fit_their_words_in_both_languages() {
        for lang in [Lang::Vi, Lang::En] {
            for k in [1.0, 1.25, 1.5, 2.0] {
                let menu = Menu::build((0, 0), k, State { lang, ..STATE }).unwrap();
                for (action, area) in menu.words.areas() {
                    if let Action::Quiet(i) = action {
                        assert!(area.width >= menu.words.chips[i].1 + 8.0, "{lang:?} at {k}: {area:?}");
                    }
                }
            }
        }
    }

    /// Draws the menu into PNG files to look at: set TINYWORLD_PREVIEW to a folder and run with `--ignored`.
    #[test]
    #[ignore = "writes pictures"]
    fn writes_pictures() {
        let folder = std::path::PathBuf::from(std::env::var("TINYWORLD_PREVIEW").unwrap());
        let busy = State {
            paused: true,
            quiet: Some(1),
            fishing: true,
            focus: true,
            vitals: true,
            hidden: true,
            ..STATE
        };
        let english = State {
            lang: Lang::En,
            ..STATE
        };
        for (name, state, hot, k) in [
            ("vi-100", STATE, Some(Action::Toggle), 1.0),
            ("vi-125", STATE, None, 1.25),
            ("busy-150", busy, Some(Action::Quit), 1.5),
            ("en-200", english, Some(Action::Quiet(2)), 2.0),
        ] {
            let started = std::time::Instant::now();
            let menu = Menu::build((0, 0), k, state).unwrap();
            println!("{name}: ready in {:?}", started.elapsed());
            let (width, height) = window_size(k);
            let pixels = Offscreen::new(width as u32, height as u32)
                .unwrap()
                .paint(|canvas| paint(canvas, &menu.words, &state, hot, k))
                .unwrap();
            image::save_buffer(
                folder.join(format!("tray-{name}.png")),
                &pixels,
                width as u32,
                height as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
}
