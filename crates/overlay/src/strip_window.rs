//! The small window for the strip with the load of the computer on the taskbar (`crate::vitals_panel`), which the overlay
//! does not reach.
//!
//! While Start, Search or another panel of Windows 11 is open, Windows lifts the taskbar above all ordinary windows, also
//! those that stay on top, and sometimes leaves it there long after. Only the windows that belong to the taskbar come
//! along. So the taskbar is made the owner of this window: Windows then keeps it above the taskbar by itself. It is no
//! child window, which Windows 11 would not draw.
//!
//! Windows with an owner share its input queue, and whoever is busy holds up the other. That is why this window has a
//! thread of its own, which does nothing but hand the mouse on to the overlay.

use crate::window;
use anyhow::{Context, Result, anyhow};
use std::sync::Once;
use std::sync::mpsc;
use std::time::Duration;
use tinyworld_backend::geometry::PhysicalRect;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GA_ROOT, GWLP_HWNDPARENT, GetAncestor,
    GetMessageW, HWND_TOPMOST, IDC_ARROW, IsWindow, LoadCursorW, MA_NOACTIVATE, MSG, PostMessageW, PostQuitMessage,
    RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetWindowLongPtrW, SetWindowPos, ShowWindowAsync, WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_SETCURSOR, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WindowFromPoint,
};
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("TinyWorldStrip");

pub struct StripWindow {
    hwnd: HWND,
    rect: PhysicalRect,
    /// The taskbar it belongs to.
    owner: isize,
    /// Left out of what others see of the screen, like the overlay (`window::set_unseen`).
    unseen: bool,
}

impl StripWindow {
    /// Hidden at first. It always takes the mouse: nothing lies below it.
    pub fn new() -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("strip".into()).spawn(move || {
            let made = create();
            let failed = made.is_err();
            let _ = tx.send(made.map(|hwnd| hwnd.0 as isize));
            if !failed {
                pump();
            }
        })?;
        let hwnd = (rx.recv_timeout(Duration::from_secs(5))).context("the window for the strip did not come")??;
        Ok(Self {
            hwnd: HWND(hwnd as _),
            rect: PhysicalRect {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
            owner: 0,
            unseen: false,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// `false` once Windows took it away, together with a taskbar that is gone.
    pub fn alive(&self) -> bool {
        // SAFETY: only asks about a handle.
        unsafe { IsWindow(Some(self.hwnd)) }.as_bool()
    }

    /// Makes the window `taskbar` the owner. After a restart of Explorer that is another one.
    pub fn belong_to(&mut self, taskbar: isize) {
        if self.owner == taskbar {
            return;
        }
        self.owner = taskbar;
        // SAFETY: sets the owner of our own window; a handle that is no window is refused.
        unsafe { SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, taskbar) };
        self.raise();
    }

    pub fn place(&mut self, rect: PhysicalRect) {
        if self.unseen != window::is_unseen() {
            self.unseen = window::is_unseen();
            window::keep_unseen(self.hwnd);
        }
        if self.rect == rect {
            return;
        }
        self.rect = rect;
        let (width, height) = (rect.width as i32, rect.height as i32);
        // SAFETY: moves our own window, without waiting for its thread.
        unsafe {
            let flags = SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.x, rect.y, width, height, flags);
        }
    }

    pub fn set_visible(&self, visible: bool) {
        // SAFETY: shows or hides our own window, without waiting for its thread.
        unsafe {
            let _ = ShowWindowAsync(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }

    /// Another window above the taskbar may stand in front, such as its menus: only the taskbar itself counts.
    pub fn covered(&self) -> bool {
        let middle = POINT {
            x: self.rect.x + self.rect.width as i32 / 2,
            y: self.rect.y + self.rect.height as i32 / 2,
        };
        // SAFETY: only asks what is there.
        let there = unsafe { GetAncestor(WindowFromPoint(middle), GA_ROOT) };
        self.owner != 0 && there.0 as isize == self.owner
    }

    /// Takes the taskbar along, so only for when that covers the strip: it would come before its own menus.
    pub fn raise(&self) {
        // SAFETY: only changes the order of our own window.
        unsafe {
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS;
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }
}

impl Drop for StripWindow {
    fn drop(&mut self) {
        // SAFETY: only the thread of the window can destroy it; one that is gone already is no harm.
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

fn create() -> Result<HWND> {
    static CLASS_MADE: Once = Once::new();
    // SAFETY: the class lives as long as the program, and `strip_proc` has the signature Windows expects.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        CLASS_MADE.call_once(|| {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(strip_proc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassExW(&class);
        });
        let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let (name, module) = (w!("TinyWorld"), Some(instance.into()));
        CreateWindowExW(style, CLASS, name, WS_POPUP, 0, 0, 1, 1, None, None, module, None)
            .map_err(|e| anyhow!("CreateWindowExW: {e}"))
    }
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: the plain message loop of this thread, until `WM_DESTROY`.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
}

/// The overlay gets the mouse as if it had been clicked itself. While the button is down all of it comes here, wherever
/// the pointer is.
unsafe extern "system" fn strip_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: only called by the thread that made the window, with the messages of that window.
    unsafe {
        match msg {
            WM_SETCURSOR => {
                window::apply_look();
                LRESULT(1)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                window::hand_on(hwnd, msg, lparam);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                if GetCapture() == hwnd {
                    window::hand_on(hwnd, msg, lparam);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                window::hand_on(hwnd, msg, lparam);
                let _ = ReleaseCapture();
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                if lparam.0 != 0 && lparam.0 != hwnd.0 as isize {
                    window::lost_mouse(lparam);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetWindow, GetWindowThreadProcessId};

    fn gone(window: &StripWindow) -> bool {
        (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(5));
            !window.alive()
        })
    }

    #[test]
    fn belongs_to_the_taskbar_and_lives_on_its_own_thread() -> Result<()> {
        // Two hidden windows in place of the taskbar before and after a restart of Explorer.
        let (first, second) = (StripWindow::new()?, StripWindow::new()?);
        let mut strip = StripWindow::new()?;
        // SAFETY: only asks about windows made here.
        let thread = |hwnd| unsafe { GetWindowThreadProcessId(hwnd, None) };
        assert_ne!(thread(strip.hwnd()), thread(first.hwnd()));
        for taskbar in [&first, &second] {
            strip.belong_to(taskbar.hwnd().0 as isize);
            // SAFETY: the same.
            assert_eq!(unsafe { GetWindow(strip.hwnd(), GW_OWNER) }?, taskbar.hwnd());
        }
        assert!(strip.alive() && !strip.covered());
        // What is left of a window whose thread has ended is no window.
        // SAFETY: closes a window made here.
        unsafe { PostMessageW(Some(strip.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0))? };
        assert!(gone(&strip));
        strip.place(PhysicalRect {
            x: -20_000,
            y: -20_000,
            width: 5,
            height: 5,
        });
        strip.set_visible(true);
        Ok(())
    }
}
