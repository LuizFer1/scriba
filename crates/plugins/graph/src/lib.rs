//! O grafo do vault: a vista, o modelo sem tela e o desenho em bitmap.

pub mod graph;
pub mod graph_model;
pub mod graph_raster;

use gpui_kit::assets::IconName;
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar, With};

const LOCALES: Locales = Locales {
    pt_br: include_str!("../locales/pt-BR.json"),
    en: include_str!("../locales/en.json"),
};

/// Fica no grupo das notas, antes de Bases.
pub const PLUGIN: Plugin = Plugin {
    id: "graph",
    profile: Profile::Full,
    locales: LOCALES,
    register,
    about: Some(About {
        icon: IconName::Network,
        group: Group::Notes,
        order: 6,
        brings: &[Brings {
            icon: IconName::Network,
            key: "plugin.graph.view",
            command: Some("graph.open"),
        }],
        with: &[With {
            id: "tasks",
            key: "plugin.graph.with.tasks",
        }],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};

fn register(cx: &mut Registrar) {
    graph::register(cx);
    // Depois de "abrir calendário", que já tem de estar registrado.
    graph::register_commands(cx);
}
