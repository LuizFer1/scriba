//! Como a página Plugins apresenta o plugin que ainda mora neste crate.

use gpui_kit::assets::IconName;

use crate::plugins::{About, Brings, Group, With};

const fn brings(icon: IconName, key: &'static str, command: Option<&'static str>) -> Brings {
    Brings { icon, key, command }
}

const fn with(id: &'static str, key: &'static str) -> With {
    With { id, key }
}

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
