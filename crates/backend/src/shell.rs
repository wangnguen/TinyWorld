//! Opens links, files and folders with the default Windows app, and tells which Windows this is.

use crate::error::{AppError, AppResult};
use crate::i18n;

/// Opens a link in the default browser. Only http and https.
pub fn open_link(url: &str) -> AppResult<()> {
    let url = url.trim();
    let ok = (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() <= 2048
        && !url.chars().any(|c| c.is_control() || c == '"');
    if !ok {
        return Err(AppError::bad_request(i18n::t("errors.badLink")));
    }
    if open_in_front(url) {
        Ok(())
    } else {
        Err(AppError::internal(i18n::t("errors.browser")))
    }
}

/// The build number of Windows, such as 19041 for Windows 10 version 2004; 0 when it is not told.
#[cfg(windows)]
pub fn windows_build() -> u32 {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        // SAFETY: made of numbers only, for which zero is a value.
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: `info` has the size it tells and outlives the call.
    unsafe { RtlGetVersion(&mut info) };
    info.dwBuildNumber
}

/// Opens something the user just asked for, on top of the window in use.
#[cfg(windows)]
pub fn open_in_front(target: &str) -> bool {
    allow_front();
    shell_open(target)
}

/// Lets what this process starts next come to the front. Windows only lets the program with the last input do that. The
/// user typed into the chat, a process of its own, or has gone on working while the pet walked to the icon, so the new
/// window would stay behind. An empty mouse event, which moves and presses nothing, makes this process the last one.
#[cfg(windows)]
pub fn allow_front() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};

    let nothing = INPUT {
        r#type: INPUT_MOUSE,
        ..Default::default()
    };
    // SAFETY: one complete event that outlives the call. Refused while an administrator window is in use: the target
    // then opens behind it.
    unsafe { SendInput(1, &nothing, size_of::<INPUT>() as i32) };
}

#[cfg(not(windows))]
pub fn open_in_front(target: &str) -> bool {
    shell_open(target)
}

/// Opens `target` (a link, app, file or folder) with the default Windows app and returns whether that worked. The window
/// may stay behind the one in use: for what the user asked for there is `open_in_front`.
#[cfg(windows)]
pub fn shell_open(target: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (verb, target) = (wide("open"), wide(target));
    // SAFETY: the strings end with 0 and outlive the call; no parent window is needed.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // The ShellExecute documentation: more than 32 is success.
    result as isize > 32
}

#[cfg(not(windows))]
pub fn shell_open(_target: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_open() {
        assert!(open_link("file:///C:/Windows").is_err());
        assert!(open_link("javascript:alert(1)").is_err());
        assert!(open_link("https://exa\nmple.com").is_err());
    }

    /// Opens Notepad from a program that is not in use, like the overlay, and closes it again:
    /// `cargo test -p tinyworld-backend opens_in_front -- --ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore = "opens a window on this computer"]
    fn opens_in_front() {
        use std::time::{Duration, Instant};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            FindWindowW, GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
        };

        let class: Vec<u16> = "Notepad\0".encode_utf16().collect();
        // SAFETY: the class name ends with 0 and outlives the calls; the handles are only compared and asked to close.
        unsafe {
            let find = || FindWindowW(class.as_ptr(), std::ptr::null());
            assert!(find().is_null(), "close Notepad first");
            let mut mine = 0;
            GetWindowThreadProcessId(GetForegroundWindow(), &mut mine);
            assert_ne!(mine, std::process::id());
            assert!(open_in_front("notepad.exe"));
            let end = Instant::now() + Duration::from_secs(5);
            while find().is_null() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
            }
            std::thread::sleep(Duration::from_millis(800));
            let window = find();
            let front = GetForegroundWindow();
            PostMessageW(window, WM_CLOSE, 0, 0);
            assert!(!window.is_null(), "Notepad did not open");
            assert_eq!(front, window, "Notepad opened behind the window in use");
        }
    }
}
