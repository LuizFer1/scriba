//! Timers: o pomodoro, as contagens, o cronômetro avulso e os alarmes, com o
//! painel, a bandeja e os avisos.

pub mod alarm_notice;
pub mod alarms;
pub mod timers;
pub mod timers_panel;

use gpui_kit::assets::IconName;
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar, With};

const LOCALES: Locales = Locales {
    pt_br: include_str!("../locales/pt-BR.json"),
    en: include_str!("../locales/en.json"),
};

pub const PLUGIN: Plugin = Plugin {
    id: "timers",
    profile: Profile::Full,
    locales: LOCALES,
    register,
    about: Some(About {
        icon: IconName::Timer,
        group: Group::Time,
        order: 3,
        brings: &[
            Brings {
                icon: IconName::PanelRight,
                key: "plugin.timers.panel",
                command: None,
            },
            Brings {
                icon: IconName::Bell,
                key: "plugin.timers.status",
                command: None,
            },
            Brings {
                icon: IconName::Menu,
                key: "plugin.timers.tray",
                command: None,
            },
        ],
        with: &[
            With {
                id: "tasks",
                key: "plugin.timers.with.tasks",
            },
            With {
                id: "tracking",
                key: "plugin.timers.with.tracking",
            },
        ],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};

// Vistas, serviços, indicadores e comandos ficam na ordem destas chamadas.
fn register(cx: &mut Registrar) {
    alarms::register(cx);
    alarm_notice::register(cx);
    timers::register(cx);
    timers_panel::register(cx);
    timers_panel::register_commands(cx);
    alarm_notice::register_commands(cx);
    scriba_plugin_calendar::events_folder::register(cx);
}
