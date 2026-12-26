//! Interface do Scriba.

pub mod app;
pub mod cli;
pub mod commands;
pub mod editor;
pub mod i18n;
pub mod keycaps;
pub mod mcp_host;
pub mod plugins;
pub mod property_field;
pub mod settings;
pub mod settings_page;
pub mod single_instance;
pub mod theme;
pub mod ui;
pub mod update;
pub mod views;
pub mod workspace;

use std::path::PathBuf;

use gpui_kit::App;

/// [`app::init`] com os plugins deste aplicativo.
pub fn init(cx: &mut App, settings: settings::Settings, dir: Option<PathBuf>) {
    app::init(cx, settings, dir, &views::PLUGINS);
}
