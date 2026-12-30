//! O acesso de agentes e [`PLUGINS`], o que o shell registra ao iniciar.

pub mod agents;

pub use scriba_shell::views::{host, park_offscreen, runtime, vault_scan};

pub use scriba_plugin_calendar::calendar::CALENDAR_VIEW;
pub use scriba_plugin_graph::graph::GRAPH_VIEW;
pub use scriba_plugin_notes::{daily, export};
pub use scriba_plugin_tasks::task_panel::TASKS_VIEW;
pub use scriba_plugin_timers::timers_panel::TIMERS_VIEW;
pub use scriba_plugin_tracking::report_view::REPORT_VIEW;

use crate::plugins::Plugin;
use scriba_plugin_audio::PLUGIN as AUDIO;
use scriba_plugin_bases::PLUGIN as BASES;
use scriba_plugin_calendar::PLUGIN as CALENDAR;
use scriba_plugin_community::PLUGIN as COMMUNITY;
use scriba_plugin_draw::PLUGIN as DRAW;
use scriba_plugin_git::PLUGIN as GIT;
use scriba_plugin_graph::PLUGIN as GRAPH;
use scriba_plugin_mermaid::PLUGIN as MERMAID;
use scriba_plugin_notes::{BACKLINKS, OUTGOING, OUTLINE, SEARCH, TAGS};
use scriba_plugin_tasks::PLUGIN as TASKS;
use scriba_plugin_timers::PLUGIN as TIMERS;
use scriba_plugin_tracking::PLUGIN as TRACKING;

/// Na ordem em que se registram, que é a das vistas.
pub const PLUGINS: [Plugin; 19] = [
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
    agents::PLUGIN,
    BASES,
    MERMAID,
    AUDIO,
    GIT,
    DRAW,
    COMMUNITY,
];
