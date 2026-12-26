//! Vistas de funcionalidades (tarefas, tempo, relatórios, pomodoro, alarmes e
//! bandeja): [`PLUGINS`] é o que o shell registra ao iniciar.
//!
//! Os serviços valem para o aplicativo inteiro e se ligam à janela principal
//! quando ela é criada, sem o shell precisar chamá-los.

mod about;
pub mod agents;
pub mod alarm_notice;
pub mod alarms;
pub mod calendar;
pub mod calendar_model;
pub mod daily;
pub mod edit;
pub mod event_dialog;
pub mod event_facts;
pub mod export;
pub mod graph;
pub mod graph_model;
pub mod graph_raster;
pub mod report_sessions;
pub mod report_view;
pub mod task_blocks;
pub mod task_facts;
pub mod task_panel;
mod task_request;
pub mod timers;
pub mod timers_panel;
pub mod tracking;
mod tracking_indicator;
mod tracking_task_action;
mod unfinished;

pub(crate) use scriba_shell::views::header;
pub use scriba_shell::views::{
    host, indicators, park_offscreen, runtime, tray, tray_model, vault_scan,
};

pub use calendar::CALENDAR_VIEW;
pub use graph::GRAPH_VIEW;
pub use report_view::REPORT_VIEW;
pub use task_panel::TASKS_VIEW;
pub use timers_panel::TIMERS_VIEW;
pub use unfinished::{ask_unfinished, resolve_unfinished};

use crate::plugins::{About, BASE, Plugin, Registrar};
use scriba_plugin_bases::PLUGIN as BASES;
use scriba_plugin_notes::{BACKLINKS, OUTGOING, OUTLINE, SEARCH, TAGS};

/// Na ordem em que se registram, que é a das vistas.
pub const PLUGINS: [Plugin; 12] = [
    SEARCH,
    TAGS,
    OUTLINE,
    BACKLINKS,
    OUTGOING,
    own("tasks", tasks, Some(about::TASKS)),
    own("calendar", calendar_view, Some(about::CALENDAR)),
    own("graph", graph_view, Some(about::GRAPH)),
    Plugin {
        needs: &["tasks"],
        ask: Some(tracking::ask_before_off),
        ..own("tracking", time_tracking, Some(about::TRACKING))
    },
    own("timers", alarms_and_timers, Some(about::TIMERS)),
    own(BASE, waiting, None),
    BASES,
];

/// Um dono com os textos deste crate.
const fn own(id: &'static str, register: fn(&mut Registrar), about: Option<About>) -> Plugin {
    Plugin {
        id,
        locales: crate::LOCALES,
        register,
        about,
        needs: &[],
        ask: None,
    }
}

fn tasks(cx: &mut Registrar) {
    task_panel::register(cx);
    task_blocks::register(cx);
    task_request::register(cx);
    task_panel::register_commands(cx);
}

// Vistas, serviços, indicadores e comandos ficam na ordem destas chamadas.

fn calendar_view(cx: &mut Registrar) {
    calendar::register(cx);
    calendar::register_commands(cx);
}

fn graph_view(cx: &mut Registrar) {
    graph::register(cx);
    // Depois de "abrir calendário", que já tem de estar registrado.
    graph::register_commands(cx);
}

fn time_tracking(cx: &mut Registrar) {
    report_view::register(cx);
    tracking::register(cx);
    tracking::register_commands(cx);
    report_view::register_commands(cx);
}

fn alarms_and_timers(cx: &mut Registrar) {
    alarms::register(cx);
    alarm_notice::register(cx);
    timers::register(cx);
    timers_panel::register(cx);
    timers_panel::register_commands(cx);
    alarm_notice::register_commands(cx);
}

/// O que ainda não é plugin.
fn waiting(cx: &mut Registrar) {
    daily::register(cx);
    // A paleta e a página de atalhos listam os comandos na ordem destas chamadas.
    daily::register_commands(cx);
    export::register_commands(cx);
    agents::register(cx);
}
