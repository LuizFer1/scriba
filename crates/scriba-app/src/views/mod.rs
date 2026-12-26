//! As diárias, a exportação, o que ainda não é plugin (acesso de agentes) e
//! [`PLUGINS`], o que o shell registra ao iniciar.

pub mod agents;
pub mod daily;
pub mod export;

pub use scriba_shell::views::{host, park_offscreen, runtime, tray_model, vault_scan};

pub use scriba_plugin_calendar::calendar::CALENDAR_VIEW;
pub use scriba_plugin_graph::graph::GRAPH_VIEW;
pub use scriba_plugin_tasks::task_panel::TASKS_VIEW;
pub use scriba_plugin_timers::timers_panel::TIMERS_VIEW;
pub use scriba_plugin_tracking::report_view::REPORT_VIEW;

use crate::plugins::{BASE, Plugin, Registrar};
use scriba_plugin_bases::PLUGIN as BASES;
use scriba_plugin_calendar::PLUGIN as CALENDAR;
use scriba_plugin_graph::PLUGIN as GRAPH;
use scriba_plugin_notes::{BACKLINKS, OUTGOING, OUTLINE, SEARCH, TAGS};
use scriba_plugin_tasks::PLUGIN as TASKS;
use scriba_plugin_timers::PLUGIN as TIMERS;
use scriba_plugin_tracking::PLUGIN as TRACKING;

/// Na ordem em que se registram, que é a das vistas.
pub const PLUGINS: [Plugin; 14] = [
    SEARCH,
    TAGS,
    OUTLINE,
    BACKLINKS,
    OUTGOING,
    TASKS,
    CALENDAR,
    GRAPH,
    TRACKING,
    TIMERS,
    daily::PLUGIN,
    export::PLUGIN,
    WAITING,
    BASES,
];

/// O que ainda não é plugin, com os textos deste crate.
const WAITING: Plugin = Plugin {
    id: BASE,
    locales: crate::LOCALES,
    register: waiting,
    about: None,
    needs: &[],
    ask: None,
};

fn waiting(cx: &mut Registrar) {
    agents::register(cx);
}
