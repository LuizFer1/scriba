//! Interface do Scriba.

pub mod cli;
pub mod mcp_host;
pub mod views;

pub use scriba_shell::{
    app, commands, editor, i18n, keycaps, plugins, property_field, settings, settings_page,
    single_instance, theme, ui, update, workspace,
};

use std::path::PathBuf;

use gpui_kit::App;

/// [`app::init`] com os plugins deste aplicativo.
pub fn init(cx: &mut App, settings: settings::Settings, dir: Option<PathBuf>) {
    app::init(cx, settings, dir, &views::PLUGINS);
}
