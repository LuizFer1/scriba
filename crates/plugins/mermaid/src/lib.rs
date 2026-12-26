//! Mermaid: os blocos ` ```mermaid ` viram diagramas em SVG, com as cores do
//! tema.

mod blocks;
mod diagram;
mod error;
mod palette;
mod view;

pub use blocks::Diagrams;
pub use diagram::{Font, Measure, draw};
pub use error::Failure;
pub use palette::{Palette, Rgb};
pub use view::label;

use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{Plugin, Profile};

pub const PLUGIN: Plugin = Plugin {
    id: "mermaid",
    profile: Profile::Notes,
    locales: Locales {
        pt_br: include_str!("../locales/pt-BR.json"),
        en: include_str!("../locales/en.json"),
    },
    register: blocks::register,
    about: None,
    needs: &[],
    ask: None,
    arrives_off: true,
};

#[cfg(test)]
mod tests;
