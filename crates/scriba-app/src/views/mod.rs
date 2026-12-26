//! Vistas de funcionalidades (tarefas, tempo, relatórios, pomodoro, alarmes e
//! bandeja), registradas no shell por [`register`].
//!
//! Os serviços valem para o aplicativo inteiro e se ligam à janela principal
//! quando ela é criada, sem o shell precisar chamá-los.

pub mod agents;
pub mod alarm_notice;
pub mod alarms;
pub mod base;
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
pub(crate) mod header;
pub mod host;
pub mod indicators;
pub mod notes;
pub mod report_sessions;
pub mod report_view;
pub mod runtime;
mod system;
pub mod task_blocks;
pub mod task_facts;
pub mod task_panel;
mod task_request;
pub mod timers;
pub mod timers_panel;
pub mod tracking;
mod tracking_indicator;
mod tracking_task_action;
pub mod tray;
mod unfinished;
pub mod vault_scan;

pub use calendar::CALENDAR_VIEW;
pub use graph::GRAPH_VIEW;
pub use report_view::REPORT_VIEW;
pub use system::park_offscreen;
pub use task_panel::TASKS_VIEW;
pub use timers_panel::TIMERS_VIEW;
pub use tray::tray_model;
pub use unfinished::{ask_unfinished, resolve_unfinished};

use gpui_kit::*;

use crate::plugins::{BASE, Plugin, Registrar};
use notes::{backlinks, outgoing, outline, query_blocks, search, tags};

/// Na ordem em que se registram, que é a das vistas.
const PLUGINS: [Plugin; 7] = [
    Plugin {
        id: "search",
        register: register_search,
    },
    Plugin {
        id: "tags",
        register: tags::register,
    },
    Plugin {
        id: "outline",
        register: outline::register,
    },
    Plugin {
        id: "backlinks",
        register: backlinks::register,
    },
    Plugin {
        id: "outgoing",
        register: outgoing::register,
    },
    Plugin {
        id: BASE,
        register: waiting,
    },
    Plugin {
        id: "bases",
        register: base::register,
    },
];

fn register_search(cx: &mut Registrar) {
    search::register(cx);
    query_blocks::register(cx);
}

/// O que ainda não é plugin. Vistas, serviços, indicadores e comandos ficam na
/// ordem destas chamadas.
fn waiting(cx: &mut Registrar) {
    task_panel::register(cx);
    calendar::register(cx);
    graph::register(cx);
    report_view::register(cx);
    alarms::register(cx);
    alarm_notice::register(cx);
    timers::register(cx);
    tracking::register(cx);
    timers_panel::register(cx);
    task_blocks::register(cx);
    task_request::register(cx);
    daily::register(cx);
    // A paleta e a página de atalhos listam os comandos na ordem destas chamadas.
    daily::register_commands(cx);
    export::register_commands(cx);
    task_panel::register_commands(cx);
    tracking::register_commands(cx);
    calendar::register_commands(cx);
    graph::register_commands(cx);
    report_view::register_commands(cx);
    timers_panel::register_commands(cx);
    alarm_notice::register_commands(cx);
    agents::register(cx);
}

/// Registra os plugins e as vistas de funcionalidades. Chamado na
/// inicialização, depois das vistas do próprio shell.
pub fn register(cx: &mut App) {
    runtime::init(cx);
    for plugin in PLUGINS {
        (plugin.register)(&mut Registrar::new(plugin.id, cx));
    }
    crate::workspace::palette::bind_keys(cx);
    tray::register(cx);
    runtime::register(cx);
}
