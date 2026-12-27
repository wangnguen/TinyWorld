//! Overlay không nhận focus. Chỉ tạo EDIT có focus dưới tiêu đề thẻ trong lúc thêm bài.
use super::{
    BORDER, WIDTH,
    list::{FIELD, HEADER, PAD},
};
use crate::sim::Point;
use anyhow::Result;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DeleteObject, HFONT, OUT_DEFAULT_PRECIS,
};
use windows::Win32::UI::{
    Controls::{EM_SETCUEBANNER, EM_SETSEL},
    Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_ESCAPE, VK_RETURN},
    WindowsAndMessaging::*,
};
use windows::core::{HSTRING, w};

#[derive(Default)]
pub struct LinkInput {
    hwnd: Option<HWND>,
    font: Option<(HFONT, i32)>,
}

impl LinkInput {
    pub fn show(&mut self, owner: HWND, origin: Point, px: f64) -> Result<()> {
        self.close();
        // SAFETY: the class comes with Windows, and `hint` ends in 0 and outlives the message, which waits for its
        // answer.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("EDIT"),
                None,
                WS_POPUP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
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
            self.place(origin, px);
            let hint = HSTRING::from(tinyworld_backend::i18n::t("musicPanel.paste"));
            SendMessageW(
                hwnd,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(hint.as_ptr() as isize)),
            );
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
        }
        Ok(())
    }

    pub fn place(&mut self, origin: Point, px: f64) {
        if let Some(hwnd) = self.hwnd {
            let scale = |v: f64| (v * px).round() as i32;
            // SAFETY: the font name is a constant that ends in 0. The old font is deleted once, after the field got the
            // new one.
            unsafe {
                // EDIT một dòng vẽ sát đỉnh. Căn giữa cả cửa sổ trong nền bo góc của thẻ.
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
                let inset = f64::from(PAD + 6.0);
                let center = f64::from(BORDER + HEADER + FIELD / 2.0);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    scale(origin.x.round() + inset),
                    scale(origin.y.round() + center - 8.0),
                    scale(WIDTH - 2.0 * inset),
                    scale(17.0),
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }

    pub fn focused(&self) -> bool {
        // SAFETY: only asks which window has the focus.
        self.hwnd.is_some_and(|hwnd| unsafe { GetFocus() == hwnd })
    }

    pub fn close(&mut self) {
        if let Some(hwnd) = self.hwnd.take() {
            // SAFETY: this thread made the window, and the font is deleted once, after the window that used it.
            unsafe {
                let _ = DestroyWindow(hwnd);
                if let Some((font, _)) = self.font.take() {
                    let _ = DeleteObject(font.into());
                }
            }
        }
    }

    /// Chỉ dịch phím của EDIT. Enter trả chữ về cho overlay, Esc huỷ.
    pub fn handle(&mut self, msg: &MSG) -> Option<String> {
        if self.hwnd != Some(msg.hwnd) {
            return None;
        }
        // SAFETY: `msg` is one of this window, and `buf` knows its own length, which `n` stays within.
        unsafe {
            if msg.message == WM_KEYDOWN {
                match msg.wParam.0 as u16 {
                    k if k == VK_ESCAPE.0 => self.close(),
                    k if k == VK_RETURN.0 => {
                        let mut buf = vec![0; GetWindowTextLengthW(msg.hwnd) as usize + 1];
                        let n = GetWindowTextW(msg.hwnd, &mut buf);
                        SendMessageW(msg.hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                        return Some(String::from_utf16_lossy(&buf[..n as usize]));
                    }
                    _ => {
                        let _ = TranslateMessage(msg);
                    }
                }
            }
        }
        None
    }
}

impl Drop for LinkInput {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Cần desktop Windows, ô nhập nhận focus"]
    fn enter_reads_link_escape_closes_edit() -> Result<()> {
        let mut input = LinkInput::default();
        input.show(HWND::default(), Point { x: -5000.0, y: -5000.0 }, 1.0)?;
        assert!(input.focused());
        let hwnd = input.hwnd.unwrap();
        let url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL0123456789abcdefghijklmnopqrstuvwxyz&index=15";
        // SAFETY: the text ends in 0 and outlives the call.
        unsafe {
            SetWindowTextW(hwnd, &HSTRING::from(url))?;
        }
        let mut msg = MSG {
            hwnd,
            message: WM_KEYDOWN,
            wParam: WPARAM(VK_RETURN.0 as usize),
            ..Default::default()
        };
        assert_eq!(input.handle(&msg).as_deref(), Some(url));
        msg.wParam = WPARAM(VK_ESCAPE.0 as usize);
        assert_eq!(input.handle(&msg), None);
        // SAFETY: only asks about a handle.
        assert!(!unsafe { IsWindow(Some(hwnd)).as_bool() });
        Ok(())
    }
}
