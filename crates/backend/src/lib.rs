//! Phần của TinyWorld không dính tới cách vẽ: cài đặt, log, chữ hai ngôn ngữ, thời tiết, giờ ngồi máy, chat,
//! cập nhật, theo dõi cửa sổ và màn hình của Windows. Shell Tauri (Cài đặt, Chat) và overlay cùng dùng.
//!
//! Các luồng nền gửi event qua `events::Host` chứ không gọi thẳng cửa sổ nào.

#[macro_use]
pub mod log;

pub mod activity;
pub mod alarms;
pub mod assistant;
pub mod autostart;
pub mod chat;
pub mod events;
pub mod fullscreen;
pub mod gemini;
pub mod matching;
pub mod media;
pub mod notes;
pub mod petdex;
pub mod playlist;
pub mod settings;
pub mod shell;
pub mod storage;
pub mod system;
pub mod update;
pub mod user_pets;
pub mod weather;
pub mod window_list;

pub use tinyworld_core::{error, geometry, i18n, preview, text};
