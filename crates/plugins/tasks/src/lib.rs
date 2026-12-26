//! Tarefas do vault: o leitor, a vista, o bloco `tasks`, as edições de linha e
//! o pedido de tarefa que vem de fora.

pub mod edit;
pub mod task_blocks;
pub mod task_facts;
pub mod task_panel;
mod task_request;

use gpui_kit::assets::IconName;
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar, With};

const LOCALES: Locales = Locales {
    pt_br: include_str!("../locales/pt-BR.json"),
    en: include_str!("../locales/en.json"),
};

pub const PLUGIN: Plugin = Plugin {
    id: "tasks",
    profile: Profile::Full,
    locales: LOCALES,
    register,
    about: Some(About {
        icon: IconName::ListChecks,
        group: Group::Time,
        order: 0,
        brings: &[
            Brings {
                icon: IconName::PanelRight,
                key: "plugin.tasks.panel",
                command: Some("tasks.open"),
            },
            Brings {
                icon: IconName::Tag,
                key: "plugin.tasks.labels",
                command: None,
            },
            Brings {
                icon: IconName::Code,
                key: "plugin.tasks.blocks",
                command: None,
            },
            Brings {
                icon: IconName::Terminal,
                key: "plugin.tasks.command",
                command: None,
            },
        ],
        with: &[
            With {
                id: "daily",
                key: "plugin.tasks.with.daily",
            },
            With {
                id: "tracking",
                key: "plugin.tasks.with.tracking",
            },
            With {
                id: "calendar",
                key: "plugin.tasks.with.calendar",
            },
            With {
                id: "graph",
                key: "plugin.tasks.with.graph",
            },
            With {
                id: "agents",
                key: "plugin.tasks.with.agents",
            },
        ],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};

fn register(cx: &mut Registrar) {
    task_panel::register(cx);
    task_blocks::register(cx);
    task_request::register(cx);
    task_panel::register_commands(cx);
}
