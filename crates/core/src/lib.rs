//! Types shared by the simulation, the backend and the overlay: settings, geometry, windows, media, preview and
//! localized text. No network, files or rendering. The only Windows call reads the display language in `i18n`.

pub mod error;
pub mod geometry;
pub mod i18n;
pub mod media;
pub mod preview;
pub mod settings;
pub mod text;
pub mod window_list;
