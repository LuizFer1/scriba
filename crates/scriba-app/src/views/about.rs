//! Como a página Plugins apresenta os cinco plugins que ainda moram neste crate.

use gpui_kit::assets::IconName;

use crate::plugins::{About, Brings, Group, With};

const fn brings(icon: IconName, key: &'static str, command: Option<&'static str>) -> Brings {
    Brings { icon, key, command }
}

const fn with(id: &'static str, key: &'static str) -> With {
    With { id, key }
}

pub(super) const TASKS: About = About {
    icon: IconName::ListChecks,
    group: Group::Time,
    order: 0,
    brings: &[
        brings(
            IconName::PanelRight,
            "plugin.tasks.panel",
            Some("tasks.open"),
        ),
        brings(IconName::Tag, "plugin.tasks.labels", None),
        brings(IconName::Code, "plugin.tasks.blocks", None),
        brings(IconName::Terminal, "plugin.tasks.command", None),
    ],
    with: &[
        with("tracking", "plugin.tasks.with.tracking"),
        with("calendar", "plugin.tasks.with.calendar"),
        with("graph", "plugin.tasks.with.graph"),
    ],
};

pub(super) const CALENDAR: About = About {
    icon: IconName::CalendarDays,
    group: Group::Time,
    order: 1,
    brings: &[
        brings(IconName::CalendarDays, "plugin.calendar.view", None),
        brings(IconName::Terminal, "plugin.calendar.new", None),
    ],
    with: &[
        with("tasks", "plugin.calendar.with.tasks"),
        with("tracking", "plugin.calendar.with.tracking"),
    ],
};

/// Fica no grupo das notas, antes de Bases.
pub(super) const GRAPH: About = About {
    icon: IconName::Network,
    group: Group::Notes,
    order: 5,
    brings: &[brings(
        IconName::Network,
        "plugin.graph.view",
        Some("graph.open"),
    )],
    with: &[with("tasks", "plugin.graph.with.tasks")],
};

pub(super) const TRACKING: About = About {
    icon: IconName::ChartColumn,
    group: Group::Time,
    order: 2,
    brings: &[
        brings(IconName::Play, "plugin.tracking.timer", Some("time.toggle")),
        brings(IconName::ChartColumn, "plugin.tracking.report", None),
        brings(IconName::PanelBottom, "plugin.tracking.status", None),
    ],
    with: &[with("tasks", "plugin.tracking.with.tasks")],
};

pub(super) const TIMERS: About = About {
    icon: IconName::Timer,
    group: Group::Time,
    order: 3,
    brings: &[
        brings(IconName::PanelRight, "plugin.timers.panel", None),
        brings(IconName::Bell, "plugin.timers.status", None),
        brings(IconName::Menu, "plugin.timers.tray", None),
    ],
    with: &[
        with("tasks", "plugin.timers.with.tasks"),
        with("tracking", "plugin.timers.with.tracking"),
    ],
};
