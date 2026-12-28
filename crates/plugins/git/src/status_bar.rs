//! O Git na barra de status. Sem repositório lido, nada.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::{SPACE_1P5, STATUS_ICON};
use scriba_shell::views::host::{self, StatusItem};
use scriba_shell::views::tray::show_view;

use crate::panel::VIEW;
use crate::summary::{Badge, badge};
use crate::{Repository, shared};

pub(crate) fn register(cx: &mut Registrar) {
    host::register_status_item(
        cx,
        StatusItem {
            id: "git",
            order: 20,
            render,
        },
    );
}

fn render(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let service = shared(cx);
    let service = service.read(cx);
    let Repository::Ready(status) = service.repository() else {
        return None;
    };
    let badge = badge(status, service.step(), service.stop());
    let theme = cx.theme();
    let (selector, icon, color) = match badge {
        Badge::UpToDate | Badge::Saved => (
            "status-git-clean",
            IconName::GitBranch,
            theme.secondary_foreground,
        ),
        Badge::Pending(_) | Badge::ToSave(_) => (
            "status-git-pending",
            IconName::GitBranch,
            theme.secondary_foreground,
        ),
        Badge::Stopped => (
            "status-git-stopped",
            IconName::CloudOff,
            theme.secondary_foreground,
        ),
        Badge::Syncing => (
            "status-git-syncing",
            IconName::RefreshCw,
            theme.secondary_foreground,
        ),
        Badge::Conflicts(_) => (
            "status-git-conflicts",
            IconName::TriangleAlert,
            theme.warning,
        ),
    };
    let item = div()
        .id("status-git")
        .debug_selector(move || selector.to_owned())
        .h_flex()
        .gap(zoomed(cx, SPACE_1P5))
        .cursor_pointer()
        .on_click(|_, _, cx| cx.defer(|cx| show_view(cx, VIEW)))
        .child(
            Icon::new(icon)
                .size(zoomed(cx, STATUS_ICON))
                .text_color(color),
        )
        .child(badge.text());
    Some(item.into_any_element())
}
