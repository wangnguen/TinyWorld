//! Phần của TinyWorld không dính tới cách vẽ: cài đặt, log, chữ hai ngôn ngữ, thời tiết, giờ ngồi máy, chat,
//! cập nhật, theo dõi cửa sổ và màn hình của Windows. Shell Tauri (Cài đặt, Chat) và overlay cùng dùng.
//!
//! Các luồng nền gửi event qua `events::Host` chứ không gọi thẳng cửa sổ nào.

#[macro_use]
pub mod log;

pub mod activity;
pub mod ai_alerts;
pub mod ai_hooks;
pub mod ai_limits;
pub mod ai_news;
pub mod alarm_days;
pub mod alarms;
pub mod autostart;
pub mod backup;
pub mod events;
pub mod files;
pub mod fullscreen;
pub mod media;
pub mod notes;
pub mod petdex;
pub mod playlist;
pub mod settings;
pub mod shell;
pub mod storage;
pub mod taskbar;
pub mod update;
pub mod user_pets;
pub mod vitals;
pub mod weather;
pub mod window_list;
pub mod work;
pub mod youtube;

pub use tinyworld_core::{error, geometry, i18n, preview, text};
