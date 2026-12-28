//! The overlay never takes the focus. Only while something is typed there is a small EDIT window of Windows with the focus
//! above the drawn field: for the link of a song, or a password.

use crate::sim::Rect;
use anyhow::Result;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DeleteObject, HFONT, InvalidateRect,
    OUT_DEFAULT_PRECIS,
};
use windows::Win32::UI::{
    Controls::{EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETPASSWORDCHAR, EM_SETSEL},
    Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_ESCAPE, VK_RETURN},
    WindowsAndMessaging::*,
};
use windows::core::{HSTRING, w};

/// How high the window is for one line (CSS pixels).
pub const LINE: f64 = 17.0;
/// Stands for each letter of a password.
const DOT: usize = '●' as usize;
/// No password is longer.
const SECRET_MOST: usize = 256;

#[derive(Default)]
pub struct Field {
    hwnd: Option<HWND>,
    font: Option<(HFONT, i32)>,
    hint: String,
    /// What the user worked in before. It gets the keys back.
    before: Option<HWND>,
}

impl Field {
    /// Opens it at `area` (CSS pixels of all screens) and gives it the focus. `hint` shows while it is empty. `secret`: it
    /// takes a password. `now`: the user waits for it, and the keys may be taken from the program in front.
    pub fn show(&mut self, owner: HWND, area: Rect, px: f64, hint: &str, secret: bool, now: bool) -> Result<()> {
        self.close();
        let style = ES_AUTOHSCROLL | if secret { ES_PASSWORD } else { 0 };
        // SAFETY: the class comes with Windows, and the messages take plain values.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("EDIT"),
                None,
                WS_POPUP | WINDOW_STYLE(style as u32),
                0,
                0,
                1,
                1,
                Some(owner),
                None,
                None,
                None,
            )?;
            self.hwnd = Some(hwnd);
            crate::window::keep_unseen(hwnd);
            self.place(area, px);
            if secret {
                self.set_seen(false);
                SendMessageW(hwnd, EM_SETLIMITTEXT, Some(WPARAM(SECRET_MOST)), None);
            }
            self.set_hint(hint);
            let _ = ShowWindow(hwnd, SW_SHOW);
            self.before = Some(GetForegroundWindow()).filter(|before| !before.is_invalid() && *before != owner);
            if now {
                // After a drop the last input was for the program that the files came from.
                tinyworld_backend::shell::allow_front();
            }
            let in_front = SetForegroundWindow(hwnd).as_bool();
            // A password field must not look ready while the keys go to another program: without the focus it has no caret.
            let ready = in_front || !secret;
            let _ = SetFocus(ready.then_some(hwnd));
        }
        Ok(())
    }

    /// Shows while the field is empty.
    pub fn set_hint(&mut self, hint: &str) {
        if self.hint == hint {
            return;
        }
        if let Some(hwnd) = self.hwnd {
            let text = HSTRING::from(hint);
            // SAFETY: the text ends in 0 and outlives the message, which waits for its answer.
            unsafe {
                SendMessageW(
                    hwnd,
                    EM_SETCUEBANNER,
                    Some(WPARAM(1)),
                    Some(LPARAM(text.as_ptr() as isize)),
                );
            }
            self.hint = hint.to_owned();
        }
    }

    /// The keys of the user go here. Windows may refuse that to a program that was not used last: files are dropped from
    /// another one.
    pub fn in_front(&self) -> bool {
        // SAFETY: only asks which window is in front.
        self.hwnd.is_some_and(|hwnd| unsafe { GetForegroundWindow() == hwnd })
    }

    pub fn place(&mut self, area: Rect, px: f64) {
        if let Some(hwnd) = self.hwnd {
            let scale = |v: f64| (v * px).round() as i32;
            // SAFETY: the font name is a constant that ends in 0. The old font is deleted once, after the field got the
            // new one.
            unsafe {
                let size = scale(12.0);
                if self.font.map(|(_, height)| height) != Some(size) {
                    let font = CreateFontW(
                        -size,
                        0,
                        0,
                        0,
                        400,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET,
                        OUT_DEFAULT_PRECIS,
                        CLIP_DEFAULT_PRECIS,
                        CLEARTYPE_QUALITY,
                        0,
                        w!("Segoe UI"),
                    );
                    if !font.is_invalid() {
                        SendMessageW(hwnd, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
                        if let Some((old, _)) = self.font.replace((font, size)) {
                            let _ = DeleteObject(old.into());
                        }
                    }
                }
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    scale(area.x),
                    scale(area.y),
                    scale(area.width),
                    scale(area.height),
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.hwnd.is_some()
    }

    pub fn focused(&self) -> bool {
        // SAFETY: only asks which window has the focus.
        self.hwnd.is_some_and(|hwnd| unsafe { GetFocus() == hwnd })
    }

    /// Shows the letters of a password, or dots.
    pub fn set_seen(&self, seen: bool) {
        if let Some(hwnd) = self.hwnd {
            let sign = if seen { 0 } else { DOT };
            // SAFETY: takes plain values, and draws all of the window again.
            unsafe {
                SendMessageW(hwnd, EM_SETPASSWORDCHAR, Some(WPARAM(sign)), None);
                let _ = InvalidateRect(Some(hwnd), None, true);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        // SAFETY: only asks for a length.
        self.hwnd.is_none_or(|hwnd| unsafe { GetWindowTextLengthW(hwnd) == 0 })
    }

    pub fn text(&self) -> String {
        let Some(hwnd) = self.hwnd else {
            return String::new();
        };
        // SAFETY: `buf` knows its own length, which `n` stays within.
        unsafe {
            let mut buf = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
            let n = GetWindowTextW(hwnd, &mut buf);
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }

    /// As if it was typed.
    #[cfg(any(test, debug_assertions))]
    pub fn set_text(&self, text: &str) {
        if let Some(hwnd) = self.hwnd {
            // SAFETY: the text ends in 0 and outlives the call.
            let _ = unsafe { SetWindowTextW(hwnd, &HSTRING::from(text)) };
        }
    }

    pub fn close(&mut self) {
        self.hint.clear();
        let before = self.before.take().filter(|_| self.in_front());
        if let Some(hwnd) = self.hwnd.take() {
            // SAFETY: `before` may be gone, which only fails. This thread made the window, and the font is deleted once, after the window that used it.
            unsafe {
                if let Some(before) = before {
                    let _ = SetForegroundWindow(before);
                }
                let _ = DestroyWindow(hwnd);
                if let Some((font, _)) = self.font.take() {
                    let _ = DeleteObject(font.into());
                }
            }
        }
    }

    /// Turns its keys into letters. Enter returns the text, Esc closes it.
    pub fn handle(&mut self, msg: &MSG) -> Option<String> {
        if self.hwnd != Some(msg.hwnd) || msg.message != WM_KEYDOWN {
            return None;
        }
        match msg.wParam.0 as u16 {
            k if k == VK_ESCAPE.0 => self.close(),
            k if k == VK_RETURN.0 => {
                // SAFETY: takes plain values.
                unsafe { SendMessageW(msg.hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
                return Some(self.text());
            }
            _ => {
                // SAFETY: `msg` is one of this window.
                let _ = unsafe { TranslateMessage(msg) };
            }
        }
        None
    }
}

impl Drop for Field {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a desktop: the field takes the focus"]
    fn enter_reads_the_text_and_escape_closes_the_field() -> Result<()> {
        let area = Rect {
            x: -5000.0,
            y: -5000.0,
            width: 200.0,
            height: LINE,
        };
        for secret in [false, true] {
            let mut field = Field::default();
            field.show(HWND::default(), area, 1.0, "hint", secret, false)?;
            assert!(field.is_open() && field.is_empty());
            let hwnd = field.hwnd.unwrap();
            let url =
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL0123456789abcdefghijklmnopqrstuvwxyz&index=15";
            field.set_text(url);
            let mut msg = MSG {
                hwnd,
                message: WM_KEYDOWN,
                wParam: WPARAM(VK_RETURN.0 as usize),
                ..Default::default()
            };
            assert_eq!(field.handle(&msg).as_deref(), Some(url));
            msg.wParam = WPARAM(VK_ESCAPE.0 as usize);
            assert_eq!(field.handle(&msg), None);
            assert!(!field.is_open());
            // SAFETY: only asks about a handle.
            assert!(!unsafe { IsWindow(Some(hwnd)).as_bool() });
        }
        Ok(())
    }
}
