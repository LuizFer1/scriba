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

/// Os textos deste crate. [`init`] os junta; quem usa textos sem abrir a
/// janela (linha de comando, MCP) chama [`i18n::add`] antes.
pub const LOCALES: i18n::Locales = i18n::Locales {
    pt_br: include_str!("../locales/pt-BR.json"),
    en: include_str!("../locales/en.json"),
};

/// [`app::init`] com os plugins deste aplicativo.
pub fn init(cx: &mut App, settings: settings::Settings, dir: Option<PathBuf>) {
    app::init(cx, settings, dir, &views::PLUGINS);
}
