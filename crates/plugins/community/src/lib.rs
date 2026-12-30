//! Os plugins da comunidade dentro do Scriba. O motor, o pacote e o catálogo
//! ficam em `scriba-community`, que não conhece a janela.

mod access;
mod ask;
mod blocks;
mod catalog;
mod check;
mod content;
mod context;
mod drawing;
mod events;
mod export;
mod icon;
mod install;
mod notes;
mod notices;
mod options;
mod panel;
mod service;
mod status;
mod tab;
mod undo;

pub use blocks::Blocks;
pub use catalog::{install_published, use_catalog};
pub use check::{AROUND, check, explain};
pub use install::install_from;
pub use panel::PanelView;
pub use service::{Community, community, use_folder, use_network};

use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{Plugin, Profile};

pub const LOCALES: Locales = Locales {
    pt_br: include_str!("../locales/pt-BR.json"),
    en: include_str!("../locales/en.json"),
};

/// O que recebe os plugins da comunidade. Não é um plugin que se desliga: fica
/// fora da página, e sem nenhum instalado não acrescenta nada.
pub const PLUGIN: Plugin = Plugin {
    id: "community",
    profile: Profile::Notes,
    locales: LOCALES,
    register: service::register,
    about: None,
    needs: &[],
    ask: None,
    arrives_off: false,
};
