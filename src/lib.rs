//! Shiftella — the game library. `main.rs` only starts [`app::run`]; the demos in
//! `examples/` use the same modules.

pub mod app;
pub mod audio;
pub mod camera;
pub mod clock;
pub mod content;
pub mod crashlog;
pub mod cutscene;
#[cfg(feature = "dev")]
pub mod dev;
pub mod i18n;
pub mod links;
pub mod map;
pub mod minigame;
pub mod palette;
pub mod platform;
pub mod profile;
pub mod render;
pub mod save;
pub mod screens;
pub mod settings;
pub mod shapes;
pub mod soundscape;
pub mod sim;
pub mod ui;
