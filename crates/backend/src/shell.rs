//! Opens links, files and folders with the default Windows app.

use crate::error::{AppError, AppResult};
use crate::i18n;

/// Mở link trong câu trả lời bằng trình duyệt mặc định. Chỉ nhận http/https.
pub fn open_link(url: &str) -> AppResult<()> {
    let url = url.trim();
    let ok = (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() <= 2048
        && !url.chars().any(|c| c.is_control() || c == '"');
    if !ok {
        return Err(AppError::bad_request(i18n::t("errors.badLink")));
    }
    if shell_open(url) {
        Ok(())
    } else {
        Err(AppError::internal(i18n::t("errors.browser")))
    }
}

/// Mở `target` (link, thư mục) bằng chương trình mặc định của Windows; mở được thì `true`.
#[cfg(windows)]
pub fn shell_open(target: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (verb, target) = (wide("open"), wide(target));
    // SAFETY: các chuỗi kết thúc bằng 0 và sống tới hết lời gọi; không cần cửa sổ cha.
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
    // Theo tài liệu ShellExecute: giá trị > 32 là thành công.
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
    fn chi_mo_link_http() {
        assert!(open_link("file:///C:/Windows").is_err());
        assert!(open_link("javascript:alert(1)").is_err());
        assert!(open_link("https://exa\nmple.com").is_err());
    }
}
