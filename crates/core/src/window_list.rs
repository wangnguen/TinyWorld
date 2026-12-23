//! Windows on screen that pets can stand on. `tinyworld-backend` reads them from Win32.

use crate::geometry::Rect;
use serde::Serialize;

/// Khớp `WindowInfo` trong packages/core.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WindowInfo {
    /// HWND, không đổi trong suốt đời cửa sổ.
    pub id: isize,
    /// CSS pixel của overlay.
    pub rect: Rect,
}

/// Khớp `WindowList` trong packages/core. `windows` xếp từ trên xuống dưới theo thứ tự chồng.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowList {
    pub windows: Vec<WindowInfo>,
    /// Cửa sổ vừa bị đóng hẳn (không phải thu nhỏ hay ẩn) kể từ lần gửi trước, kèm khung lúc còn hiện.
    pub closed: Vec<WindowInfo>,
    /// Taskbar tự ẩn đang trồi lên che mép dưới overlay: mép trên của nó (CSS pixel), pet đứng trên đó.
    pub taskbar_top: Option<f64>,
}
