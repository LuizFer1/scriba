//! O quadro: desenhos do Excalidraw dentro do Scriba.

mod blocks;
mod board;
mod commands;
mod edit;
mod embed;
mod export;
mod files;
pub mod paint;
pub mod scene;

pub use board::{Board, Camera};
pub use embed::Embeds;

use gpui_kit::assets::IconName;
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar};

pub const PLUGIN: Plugin = Plugin {
    id: "draw",
    profile: Profile::Notes,
    locales: Locales {
        pt_br: include_str!("../locales/pt-BR.json"),
        en: include_str!("../locales/en.json"),
    },
    register,
    about: Some(About {
        icon: IconName::Shapes,
        group: Group::Notes,
        order: 10,
        brings: &[
            Brings {
                icon: IconName::AppWindow,
                key: "plugin.draw.tab",
                command: None,
            },
            Brings {
                icon: IconName::FileText,
                key: "plugin.draw.embeds",
                command: None,
            },
            Brings {
                icon: IconName::Plus,
                key: "plugin.draw.new",
                command: Some("draw.new"),
            },
        ],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: true,
};

fn register(cx: &mut Registrar) {
    blocks::register(cx);
    commands::register(cx);
}
