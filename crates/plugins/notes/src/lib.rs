//! Os painéis laterais de conhecimento e o bloco `query`. Cada painel se
//! registra por conta própria, pela mesma porta que qualquer outra vista
//! ([`scriba_shell::workspace::panels`]), e é um plugin separado.

pub mod backlinks;
pub mod outgoing;
mod outline;
pub mod query_blocks;
mod search;
mod tags;

use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{Plugin, Registrar};

/// Os cinco plugins dividem um crate e os textos dele.
const LOCALES: Locales = Locales {
    pt_br: include_str!("../locales/pt-BR.json"),
    en: include_str!("../locales/en.json"),
};

pub const SEARCH: Plugin = Plugin {
    id: "search",
    locales: LOCALES,
    register: register_search,
};
pub const TAGS: Plugin = Plugin {
    id: "tags",
    locales: LOCALES,
    register: tags::register,
};
pub const OUTLINE: Plugin = Plugin {
    id: "outline",
    locales: LOCALES,
    register: outline::register,
};
pub const BACKLINKS: Plugin = Plugin {
    id: "backlinks",
    locales: LOCALES,
    register: backlinks::register,
};
pub const OUTGOING: Plugin = Plugin {
    id: "outgoing",
    locales: LOCALES,
    register: outgoing::register,
};

fn register_search(cx: &mut Registrar) {
    search::register(cx);
    query_blocks::register(cx);
}
