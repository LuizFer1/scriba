//! As tags do vault em árvore; abrir uma mostra as notas que a têm.

use crate::theme::metrics::TextCaption as _;
use std::collections::BTreeSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::links::TagCount;
use scriba_core::vault::VaultPath;

use super::{command_button, empty_state, header, row};
use crate::i18n::t;
use crate::workspace::Workspace;
use crate::workspace::index::VaultIndex;
use crate::workspace::panels::PanelContext;

const INDENT: f32 = 14.;
/// Limite de notas listadas por tag.
const LIMIT: usize = 200;

pub(crate) struct Tags {
    workspace: WeakEntity<Workspace>,
    index: Entity<VaultIndex>,
    /// Em ordem de árvore: cada tag logo antes das suas subtags.
    tags: Vec<TagCount>,
    /// Abertas, em minúsculas.
    open: BTreeSet<String>,
    _subscription: Subscription,
}

fn segments(name: &str) -> Vec<String> {
    name.split('/').map(str::to_lowercase).collect()
}

/// Uma tag aparece quando todas as que a contêm estão abertas.
fn visible(name: &str, open: &BTreeSet<String>) -> bool {
    let name = name.to_lowercase();
    name.match_indices('/')
        .all(|(end, _)| open.contains(&name[..end]))
}

impl Tags {
    pub fn new(context: &PanelContext, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&context.index, |this, _, cx| this.refresh(cx));
        let mut this = Self {
            workspace: context.workspace.clone(),
            index: context.index.clone(),
            tags: Vec::new(),
            open: BTreeSet::new(),
            _subscription: subscription,
        };
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let mut tags = self.index.read(cx).data().links.tags();
        tags.sort_by_cached_key(|tag| segments(&tag.name));
        if tags != self.tags {
            self.tags = tags;
        }
        cx.notify();
    }

    fn toggle(&mut self, name: &str, cx: &mut Context<Self>) {
        let key = name.to_lowercase();
        if !self.open.remove(&key) {
            self.open.insert(key);
        }
        cx.notify();
    }
}

impl Render for Tags {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut next = 0usize;
        for tag in &self.tags {
            if !visible(&tag.name, &self.open) {
                continue;
            }
            let depth = tag.name.matches('/').count();
            let open = self.open.contains(&tag.name.to_lowercase());
            let chevron = if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            };
            let last = tag.name.rsplit('/').next().unwrap_or(&tag.name).to_owned();
            let name = tag.name.clone();
            next += 1;
            rows.push(
                row(("tag", next), cx)
                    .h_flex()
                    .gap_1()
                    .pl(px(6. + INDENT * depth as f32))
                    .child(Icon::new(chevron).small().text_color(muted))
                    .child(
                        div()
                            .h_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().flex_none().text_color(muted).child("#"))
                            .child(div().min_w_0().truncate().child(SharedString::from(last))),
                    )
                    .child(
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child(SharedString::from(tag.count.to_string())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(&name, cx)))
                    .into_any_element(),
            );
            if !open {
                continue;
            }
            let notes: Vec<VaultPath> = self.index.read(cx).data().links.notes_with_tag(&tag.name);
            for path in notes.into_iter().take(LIMIT) {
                next += 1;
                let label = SharedString::from(path.stem().to_owned());
                rows.push(
                    row(("tagged", next), cx)
                        .h_flex()
                        .gap_1p5()
                        .pl(px(28. + INDENT * depth as f32))
                        .child(Icon::new(IconName::FileText).small().text_color(muted))
                        .child(div().min_w_0().truncate().child(label))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.workspace
                                .update(cx, |workspace, cx| {
                                    workspace.open_note(&path, false, window, cx)
                                })
                                .ok();
                        }))
                        .into_any_element(),
                );
            }
        }
        let empty = self.tags.is_empty();
        div()
            .v_flex()
            .size_full()
            .child(header(t("view.tags"), cx))
            .child(
                div()
                    .id("tags")
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_1()
                    .pb_3()
                    .when(empty, |this| {
                        this.child(empty_state(
                            IconName::Tag,
                            t("tags.empty.title"),
                            t("tags.empty.text"),
                            Some(command_button(
                                "tags-empty-new",
                                "note.new",
                                "cmd.note_new",
                                &self.workspace,
                                cx,
                            )),
                            cx,
                        ))
                    })
                    .children(rows),
            )
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use std::collections::BTreeSet;

    use super::{segments, visible};

    #[test]
    fn subtags_follow_their_parent() {
        let mut names = ["a-b", "a/z", "A", "b"];
        names.sort_by_cached_key(|name| segments(name));
        assert_eq!(names, ["A", "a/z", "a-b", "b"]);
        assert!(visible("a", &BTreeSet::new()));
        assert!(!visible("A/z", &BTreeSet::new()));
        assert!(visible("A/z", &BTreeSet::from(["a".to_owned()])));
    }
}
