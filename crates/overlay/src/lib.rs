//! Overlay TinyWorld vẽ bằng DirectComposition (không WebView2): mô phỏng pet (`sim`, chuyển từ packages/sim), vẽ
//! pet và hiệu ứng, chuột, khay, các luồng nền của `tinyworld-backend`. Cửa sổ Cài đặt và khung chat vẫn là Tauri +
//! React, chạy ở tiến trình riêng lúc cần (`ipc.rs`).

#[macro_use]
extern crate tinyworld_backend;

pub(crate) use tinyworld_sim as sim;

mod actions;
mod alarm;
mod ambience;
mod app;
mod assets;
mod bubble;
mod clock;
mod commands;
mod corner_button;
mod dizzy;
mod drop_target;
mod field;
mod file_scene;
mod fishbook;
mod focus;
mod gfx;
mod ghost;
mod hook;
mod interaction;
mod ipc;
mod marquee;
mod member;
mod music_corner;
mod music_list;
mod music_panel;
mod pond;
mod quick_key;
mod random;
mod room;
mod said;
mod screens;
mod snip;
mod sprites;
mod stickies;
mod strip_window;
mod study_corner;
mod tackle;
mod tag;
mod tray;
mod view;
mod vitals_panel;
mod weather;
mod window;

pub use app::{Config, default_data_dir, run};
pub use hook::run as run_beside;
pub use ipc::ENV as IPC_ENV;
pub use pond::render_frames as render_pond_frames;
