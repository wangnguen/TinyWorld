//! Finishing touches on the frameless windows, below the level of Tauri. Windows 11 gets round corners and a thin edge in the colour
//! of the page. Windows 10 has neither setting and refuses both calls: its windows keep square corners and their shadow.

use tauri::WebviewWindow;
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, SW_HIDE, ShowWindow};
use windows_sys::w;

/// `--color-line-strong` in tokens.css, as 0x00BBGGRR.
const EDGE: u32 = 0x009f_5f3f;

pub fn finish(window: &WebviewWindow) {
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    free_top_edge(hwnd.0 as _);
    let settings = [
        (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32),
        (DWMWA_BORDER_COLOR, EDGE),
    ];
    for (name, value) in settings {
        // SAFETY: both attributes take four bytes, and `value` outlives the call. A refusal changes nothing.
        unsafe {
            DwmSetWindowAttribute(
                hwnd.0 as _,
                name as u32,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
}

/// Tauri lays an invisible strip for resizing over the top pixels of the page. It would cover the upper part of the
/// buttons in the title bar, which then light up late. Without it the window still resizes at its other edges and at all
/// four corners.
fn free_top_edge(window: windows_sys::Win32::Foundation::HWND) {
    // SAFETY: looks for a child of a live window of this process; without that child nothing happens.
    unsafe {
        let strip = FindWindowExW(
            window,
            std::ptr::null_mut(),
            w!("TAURI_DRAG_RESIZE_BORDERS"),
            std::ptr::null(),
        );
        if !strip.is_null() {
            ShowWindow(strip, SW_HIDE);
        }
    }
}
