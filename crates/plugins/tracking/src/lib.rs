//! Tempo por tarefa: o cronômetro, a sessão inacabada e o relatório.

pub mod report_sessions;
pub mod report_view;
pub mod tracking;
mod tracking_indicator;
mod tracking_task_action;
mod unfinished;

pub use unfinished::{ask_unfinished, resolve_unfinished};

use gpui_kit::assets::IconName;
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar, With};

const LOCALES: Locales = Locales {
    pt_br: include_str!("../locales/pt-BR.json"),
    en: include_str!("../locales/en.json"),
};

pub const PLUGIN: Plugin = Plugin {
    id: "tracking",
    profile: Profile::Full,
    locales: LOCALES,
    register,
    about: Some(About {
        icon: IconName::ChartColumn,
        group: Group::Time,
        order: 2,
        brings: &[
            Brings {
                icon: IconName::Play,
                key: "plugin.tracking.timer",
                command: Some("time.toggle"),
            },
            Brings {
                icon: IconName::ChartColumn,
                key: "plugin.tracking.report",
                command: None,
            },
            Brings {
                icon: IconName::PanelBottom,
                key: "plugin.tracking.status",
                command: None,
            },
        ],
        with: &[With {
            id: "tasks",
            key: "plugin.tracking.with.tasks",
        }],
    }),
    needs: &["tasks"],
    ask: Some(tracking::ask_before_off),
    arrives_off: false,
};

fn register(cx: &mut Registrar) {
    report_view::register(cx);
    tracking::register(cx);
    tracking::register_commands(cx);
    report_view::register_commands(cx);
}
