//! O executável do Scriba: a linha de comando, o MCP, o plugin Agentes e a
//! lista de plugins que o shell registra.

pub mod cli;
pub mod mcp_host;
pub mod views;

pub use scriba_shell::{
    app, commands, editor, guests, i18n, plugins, settings, settings_page, single_instance, theme,
    ui, update, workspace,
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
