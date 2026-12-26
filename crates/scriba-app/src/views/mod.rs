//! Vistas de funcionalidades (tarefas, tempo, relatórios, pomodoro, alarmes e
//! bandeja), registradas no shell por [`register`].
//!
//! Os serviços valem para o aplicativo inteiro e se ligam à janela principal
//! quando ela é criada, sem o shell precisar chamá-los.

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
pub mod query_blocks;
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

use crate::commands::shell::{self, Commands};
use crate::plugins::{BASE, Plugin, Registrar};
use crate::workspace::views::{backlinks, outgoing, outline, search, tags};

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

/// O que ainda não é plugin. Vistas, serviços e indicadores ficam na ordem
/// destas chamadas.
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
    // Os comandos do shell são registrados depois desta função.
    cx.defer(register_commands);
    runtime::register(cx);
}

fn register_commands(cx: &mut App) {
    if !cx.has_global::<Commands>() {
        return;
    }
    let registry = &mut cx.global_mut::<Commands>().registry;
    // A paleta e a página de atalhos listam nesta ordem.
    // Cada painel entra depois do anterior, a partir de "note.merge".
    search::register_commands(registry);
    tags::register_commands(registry);
    backlinks::register_commands(registry);
    outgoing::register_commands(registry);
    outline::register_commands(registry);
    daily::register_commands(registry);
    base::register_commands(registry);
    export::register_commands(registry);
    task_panel::register_commands(registry);
    tracking::register_commands(registry);
    calendar::register_commands(registry);
    graph::register_commands(registry);
    report_view::register_commands(registry);
    timers_panel::register_commands(registry);
    alarm_notice::register_commands(registry);
    shell::rebind(cx);
    shell::warn_rejected(cx);
}
