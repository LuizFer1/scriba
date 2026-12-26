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

use gpui_kit::assets::IconName;
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile};

pub const PLUGIN: Plugin = Plugin {
    id: "mermaid",
    profile: Profile::Notes,
    locales: Locales {
        pt_br: include_str!("../locales/pt-BR.json"),
        en: include_str!("../locales/en.json"),
    },
    register: blocks::register,
    about: Some(About {
        icon: IconName::Workflow,
        group: Group::Notes,
        order: 8,
        brings: &[
            Brings {
                icon: IconName::Code,
                key: "plugin.mermaid.blocks",
                command: None,
            },
            Brings {
                icon: IconName::FileDown,
                key: "plugin.mermaid.export",
                command: None,
            },
        ],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: true,
};

#[cfg(test)]
mod tests;
