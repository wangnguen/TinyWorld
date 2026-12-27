// Ẩn cửa sổ console khi build release trên Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
extern crate tinyworld_backend;

mod app_icon;
mod frame;
mod pick_file;
mod ui;

/// Không tham số: overlay (pet, khay, các luồng nền), xem `tinyworld_overlay`. `--ui`: cửa sổ Cài đặt và khung chat,
/// do overlay chạy lúc cần. Hooks of Claude Code and Codex and the uninstaller: `tinyworld_overlay::run_beside`.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--ui") {
        ui::run();
        return;
    }
    if tinyworld_overlay::run_beside(&args) {
        return;
    }
    let Some(data_dir) = tinyworld_overlay::default_data_dir() else {
        return;
    };
    let config = tinyworld_overlay::Config {
        version: env!("TINYWORLD_VERSION").to_owned(),
        data_dir,
        ui_exe: std::env::current_exe().ok(),
    };
    if let Err(e) = tinyworld_overlay::run(config) {
        log!("Overlay dừng vì lỗi: {e:#}");
    }
}
