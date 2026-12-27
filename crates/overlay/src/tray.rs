//! The icon in the system tray. The overlay has no taskbar button, so the app is controlled from here: go fishing, show
//! or hide the pets, pause, quiet, Settings, quit. The menu is drawn by the app (`tray/menu.rs`). A choice becomes an
//! `Action` that the main loop reads with `take_events`.
//!
//! Icon and menu live on a thread of their own, so drawing and showing the menu never makes a pet stutter.

mod menu;

use anyhow::{Context, Result};
use menu::{Menu, Outcome};
use std::cell::Cell;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use tinyworld_backend::geometry::PhysicalRect;
use tinyworld_backend::i18n::Lang;
use tinyworld_backend::log;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG, PostMessageW, WM_NULL};

/// The choices of Quiet: the key of the text and how long it lasts (`None`: until it is turned off).
pub const QUIET: [(&str, Option<Duration>); 3] = [
    ("tray.quiet30", Some(Duration::from_secs(30 * 60))),
    ("tray.quiet60", Some(Duration::from_secs(60 * 60))),
    ("tray.quietOn", None),
];

/// How long quitting waits for the tray thread to remove the icon.
const STOP_WAIT: Duration = Duration::from_secs(1);
/// Pressing the icon while the menu is open takes the focus away and so closes it. A press this soon after that is the
/// one that closed it, and must not open it again.
const SAME_PRESS: Duration = Duration::from_millis(300);

/// What was chosen, or the menu has closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Pause,
    /// Index in `QUIET`.
    Quiet(usize),
    /// Send a pet to the pond now, or call it back.
    Fishing,
    /// Start a focus session, or end the one that is running.
    Focus,
    /// Show or hide the card with the load of the computer.
    Vitals,
    Toggle,
    Settings,
    Quit,
    /// The menu has closed. What was chosen in it comes first.
    Closed,
}

/// What the menu shows about the app.
#[derive(Debug, Clone, Copy, PartialEq)]
struct State {
    lang: Lang,
    paused: bool,
    quiet: Option<usize>,
    /// A pet is fishing or on its way to the pond, so the item calls it back.
    fishing: bool,
    /// A focus session is running, so the item ends it.
    focus: bool,
    /// The card with the load of the computer is on.
    vitals: bool,
    /// The user has hidden the pets, so the item shows them.
    hidden: bool,
}

/// What the tray thread is told, by the main loop or by the icon.
enum Message {
    State(State),
    /// The icon at this place (screen pixels) was pressed or let go.
    Press,
    Release(PhysicalRect),
    /// The app is quitting: remove the icon and end the thread.
    Stop,
}

/// Icon của app trong exe (tài nguyên Tauri tạo lúc build); bản chạy riêng `native` không có thì dùng ảnh nhúng sẵn.
const ICON_RESOURCE: u16 = 32512;

/// Cỡ icon nhỏ của hệ thống: 16 px ở 100%, 24 px ở 150%... icon.ico có bản 16/24/32 px vẽ tay theo lưới pixel.
fn small_size() -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
    // SAFETY: takes a plain value and gives back a number.
    match unsafe { GetSystemMetrics(SM_CXSMICON) } {
        n if n > 0 => n as u32,
        _ => 16,
    }
}

fn icon() -> Option<Icon> {
    let size = small_size();
    if let Ok(icon) = Icon::from_resource(ICON_RESOURCE, Some((size, size))) {
        return Some(icon);
    }
    let image = image::load_from_memory(include_bytes!("../../../apps/desktop/src-tauri/icons/32x32.png"))
        .ok()?
        .into_rgba8();
    let (width, height) = image.dimensions();
    Icon::from_rgba(image.into_raw(), width, height).ok()
}

/// The main loop's side of the tray icon.
pub struct Tray {
    /// Hidden window of `tray-icon` on the tray thread. A message posted there makes the thread read `messages`.
    hwnd: isize,
    messages: Sender<Message>,
    events: Receiver<Action>,
    /// Closed once the tray thread has ended and removed the icon.
    done: Receiver<()>,
    state: Cell<State>,
}

impl Tray {
    /// Puts the icon in the tray on a thread of its own. `wake` wakes the main loop whenever something was chosen or the
    /// menu closed. `on_open` runs on the tray thread right before the menu shows.
    pub fn new(lang: Lang, wake: fn(), on_open: impl Fn() + Send + 'static) -> Result<Self> {
        let (tx, events) = mpsc::channel();
        let (messages, received) = mpsc::channel();
        let clicks = messages.clone();
        // Runs on the tray thread, inside the dispatch of the message from the icon.
        TrayIconEvent::set_event_handler(Some(move |event| {
            let message = match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left | MouseButton::Right,
                    button_state,
                    rect,
                    ..
                } => match button_state {
                    MouseButtonState::Down => Message::Press,
                    MouseButtonState::Up => Message::Release(PhysicalRect {
                        x: rect.position.x as i32,
                        y: rect.position.y as i32,
                        width: rect.size.width,
                        height: rect.size.height,
                    }),
                },
                _ => return,
            };
            let _ = clicks.send(message);
        }));
        let state = State {
            lang,
            paused: false,
            quiet: None,
            fishing: false,
            focus: false,
            vitals: false,
            hidden: false,
        };
        let (ready_tx, ready) = mpsc::channel();
        let (done_tx, done) = mpsc::channel::<()>();
        std::thread::spawn(move || {
            let _done = done_tx;
            let icon = match build_icon() {
                Ok(icon) => icon,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let _ = ready_tx.send(Ok(icon.window_handle() as isize));
            serve(state, &received, &on_open, |action| {
                let _ = tx.send(action);
                wake();
            });
        });
        let hwnd = ready.recv().context("luồng khay dừng trước khi tạo icon")??;
        Ok(Self {
            hwnd,
            messages,
            events,
            done,
            state: Cell::new(state),
        })
    }

    /// What was chosen (and whether the menu closed) since the last call.
    pub fn take_events(&self) -> Vec<Action> {
        self.events.try_iter().collect()
    }

    pub fn set_paused(&self, paused: bool) {
        self.change(|state| state.paused = paused);
    }

    pub fn set_quiet(&self, choice: Option<usize>) {
        self.change(|state| state.quiet = choice);
    }

    /// A pet is fishing or on its way to the pond.
    pub fn set_fishing(&self, fishing: bool) {
        self.change(|state| state.fishing = fishing);
    }

    /// A focus session is running.
    pub fn set_focus(&self, focus: bool) {
        self.change(|state| state.focus = focus);
    }

    /// The card with the load of the computer is on.
    pub fn set_vitals(&self, vitals: bool) {
        self.change(|state| state.vitals = vitals);
    }

    /// The user has hidden the pets.
    pub fn set_hidden(&self, hidden: bool) {
        self.change(|state| state.hidden = hidden);
    }

    pub fn set_lang(&self, lang: Lang) {
        self.change(|state| state.lang = lang);
    }

    /// Tells the menu about a change; an open menu shows it at once.
    fn change(&self, set: impl FnOnce(&mut State)) {
        let mut state = self.state.get();
        set(&mut state);
        if state != self.state.replace(state) {
            self.send(Message::State(state));
        }
    }

    fn send(&self, message: Message) {
        let _ = self.messages.send(message);
        // SAFETY: only posts a message; a window that is gone does not get it.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as _)), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.send(Message::Stop);
        // Chờ luồng khay gỡ icon, không thì icon còn trên khay tới lúc rê chuột qua.
        let _ = self.done.recv_timeout(STOP_WAIT);
    }
}

fn build_icon() -> Result<TrayIcon> {
    let mut builder = TrayIconBuilder::new().with_tooltip("TinyWorld");
    if let Some(icon) = icon() {
        builder = builder.with_icon(icon);
    }
    Ok(builder.build()?)
}

/// The loop of the tray thread, until `Message::Stop`.
fn serve(mut state: State, messages: &Receiver<Message>, on_open: &impl Fn(), send: impl Fn(Action)) {
    let mut open: Option<Menu> = None;
    let mut closed_at: Option<Instant> = None;
    let mut ignore_release = false;
    let mut msg = MSG::default();
    // GetMessageW trả 0 lúc gặp WM_QUIT, -1 lúc lỗi.
    // SAFETY: `msg` has room for one message.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        // SAFETY: `GetMessageW` has just filled in `msg`.
        unsafe { DispatchMessageW(&msg) };
        for input in menu::take_input() {
            let Some(shown) = &mut open else { continue };
            let outcome = shown.input(input).unwrap_or_else(|e| {
                log!("Menu khay lỗi: {e:#}");
                Outcome::Close
            });
            if let Outcome::Chosen(action) = outcome {
                send(action);
            }
            if outcome == Outcome::Close || matches!(outcome, Outcome::Chosen(action) if menu::closes(action)) {
                open = None;
                closed_at = Some(Instant::now());
                send(Action::Closed);
            }
        }
        for message in messages.try_iter() {
            match message {
                Message::State(now) => {
                    state = now;
                    if let Some(Err(e)) = open.as_mut().map(|menu| menu.update(state)) {
                        log!("Menu khay lỗi: {e:#}");
                    }
                }
                Message::Press => ignore_release = closed_at.is_some_and(|at| at.elapsed() < SAME_PRESS),
                Message::Release(icon) => {
                    if !std::mem::take(&mut ignore_release) && open.is_none() {
                        on_open();
                        match Menu::open(icon, state) {
                            Ok(menu) => open = Some(menu),
                            Err(e) => {
                                log!("Không mở được menu khay: {e:#}");
                                send(Action::Closed);
                            }
                        }
                    }
                }
                Message::Stop => return,
            }
        }
    }
}
