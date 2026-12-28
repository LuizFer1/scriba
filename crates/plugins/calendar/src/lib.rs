//! Calendário: a vista de mês, semana e dia, o formulário de evento e o leitor
//! dos eventos das notas.

pub mod calendar;
pub mod calendar_model;
pub mod event_dialog;
pub mod event_facts;
pub mod events_folder;

use gpui_kit::assets::IconName;
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar, With};

const LOCALES: Locales = Locales {
    pt_br: include_str!("../locales/pt-BR.json"),
    en: include_str!("../locales/en.json"),
};

pub const PLUGIN: Plugin = Plugin {
    id: "calendar",
    profile: Profile::Full,
    locales: LOCALES,
    register,
    about: Some(About {
        icon: IconName::CalendarDays,
        group: Group::Time,
        order: 1,
        brings: &[
            Brings {
                icon: IconName::CalendarDays,
                key: "plugin.calendar.view",
                command: None,
            },
            Brings {
                icon: IconName::Terminal,
                key: "plugin.calendar.new",
                command: None,
            },
        ],
        with: &[
            With {
                id: "daily",
                key: "plugin.calendar.with.daily",
            },
            With {
                id: "tasks",
                key: "plugin.calendar.with.tasks",
            },
            With {
                id: "tracking",
                key: "plugin.calendar.with.tracking",
            },
        ],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};

fn register(cx: &mut Registrar) {
    calendar::register(cx);
    calendar::register_commands(cx);
    events_folder::register(cx);
}
