//! O quadro: desenhos do Excalidraw dentro do Scriba.

mod blocks;
mod board;
mod edit;
mod embed;
mod export;
mod files;
pub mod paint;
pub mod scene;

pub use board::{Board, Camera};
pub use embed::Embeds;

use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{Plugin, Profile};

pub const PLUGIN: Plugin = Plugin {
    id: "draw",
    profile: Profile::Notes,
    locales: Locales {
        pt_br: include_str!("../locales/pt-BR.json"),
        en: include_str!("../locales/en.json"),
    },
    register: blocks::register,
    // O cartão na página Plugins vem com o comando de criar desenho.
    about: None,
    needs: &[],
    ask: None,
    arrives_off: false,
};
