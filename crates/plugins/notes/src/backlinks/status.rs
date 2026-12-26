//! Na barra de estado, quantas notas apontam para a nota em foco.

use std::collections::HashSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, StyledExt as _};
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use scriba_shell::app::zoomed;
use scriba_shell::i18n::tf;
use scriba_shell::theme::metrics::SPACE_1P5;
use scriba_shell::workspace::panels::PanelContext;
use scriba_shell::workspace::status_items::NoteStatus;

pub(super) const ITEM: NoteStatus = NoteStatus {
    id: "backlinks",
    title_key: "status.item.backlinks",
    render,
};

fn render(path: &VaultPath, context: &PanelContext, cx: &mut App) -> Option<AnyElement> {
    let data = context.index.read(cx).data();
    let sources: HashSet<_> = data
        .links
        .backlinks(path)
        .into_iter()
        .map(|link| link.source.clone())
        .collect();
    let count = sources.len();
    drop(data);
    if count == 0 {
        return None;
    }
    let workspace = context.workspace.clone();
    let key = if count == 1 {
        "status.backlinks_one"
    } else {
        "status.backlinks"
    };
    let item = div()
        .id("status-backlinks")
        .debug_selector(move || format!("status-backlinks-{count}"))
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            workspace
                .update(cx, |this, cx| this.open_view("backlinks", window, cx))
                .ok();
        })
        .h_flex()
        .gap(zoomed(cx, SPACE_1P5))
        .child(Icon::new(IconName::Link).size(zoomed(cx, 14.)))
        .child(tf(key, &[("count", &count.to_string())]));
    Some(item.into_any_element())
}
