//! System-wide shortcut that opens the Tasks box. Windows reports it to the overlay window (`WM_HOTKEY`); no keyboard hook
//! is involved, so the overlay never sees any other key.

use std::time::{Duration, Instant};
use tinyworld_backend::settings::QuickKey;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
};

const ID: i32 = 1;
/// Settings pauses the shortcut while the user presses a new one. If it never says it is done, listen again after this
/// long. Longer than `WAIT_MS` in ShortcutField.tsx.
const PAUSE: Duration = Duration::from_secs(15);

fn modifiers(key: QuickKey) -> HOT_KEY_MODIFIERS {
    [
        (key.ctrl, MOD_CONTROL),
        (key.alt, MOD_ALT),
        (key.shift, MOD_SHIFT),
        (key.win, MOD_WIN),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .fold(MOD_NOREPEAT, |all, (_, modifier)| all | modifier)
}

pub struct Shortcut {
    hwnd: HWND,
    wanted: Option<QuickKey>,
    held: Option<QuickKey>,
    taken: bool,
    paused_until: Option<Instant>,
}

impl Shortcut {
    /// `hwnd` must belong to the calling thread, and so must every later call.
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            wanted: None,
            held: None,
            taken: false,
            paused_until: None,
        }
    }

    /// Listens for `key` from now on; `None` gives the keys back to the other apps.
    pub fn set(&mut self, key: Option<QuickKey>) {
        self.wanted = key;
        self.apply();
    }

    /// Lets the keys through to the window in use, or takes them back.
    pub fn pause(&mut self, paused: bool) {
        self.paused_until = paused.then(|| Instant::now() + PAUSE);
        self.apply();
    }

    /// Ends a pause that nobody ended.
    pub fn tick(&mut self, now: Instant) {
        if self.paused_until.is_some_and(|until| now >= until) {
            self.pause(false);
        }
    }

    fn apply(&mut self) {
        let key = self.wanted.filter(|_| self.paused_until.is_none());
        if key.is_some() && self.held == key {
            return;
        }
        if self.held.take().is_some() {
            // SAFETY: the shortcut was registered by this thread for this window.
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), ID) };
        }
        self.taken = false;
        let Some(key) = key else {
            return;
        };
        // SAFETY: plain values; the window lives as long as the overlay.
        match unsafe { RegisterHotKey(Some(self.hwnd), ID, modifiers(key), u32::from(key.code)) } {
            Ok(()) => self.held = Some(key),
            Err(e) => {
                self.taken = true;
                log!("Could not register the shortcut {key}: {e}");
            }
        }
    }

    /// Another app already uses the chosen keys.
    pub fn taken(&self) -> bool {
        self.taken
    }
}
