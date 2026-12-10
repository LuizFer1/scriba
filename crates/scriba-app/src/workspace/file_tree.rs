//! A árvore de arquivos da barra lateral. É uma vista registrada como qualquer
//! outra: sabe do vault pelo [`VaultModel`] e age pela janela.

use std::collections::BTreeSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::fs::Node;
use super::panels::{PanelContext, VaultModel};
use crate::i18n::t;

const ROW_HEIGHT: f32 = 26.;
const INDENT: f32 = 14.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub path: VaultPath,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
    pub label: String,
}

/// As linhas visíveis, na ordem em que aparecem.
pub(crate) fn visible_rows(tree: &[Node], expanded: &BTreeSet<VaultPath>) -> Vec<Row> {
    fn walk(nodes: &[Node], depth: usize, expanded: &BTreeSet<VaultPath>, out: &mut Vec<Row>) {
        for node in nodes {
            let open = node.is_dir && expanded.contains(&node.path);
            out.push(Row {
                path: node.path.clone(),
                depth,
                is_dir: node.is_dir,
                expanded: open,
                label: node.label().to_owned(),
            });
            if open {
                walk(&node.children, depth + 1, expanded, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(tree, 0, expanded, &mut out);
    out
}

pub(crate) struct FileTree {
    workspace: WeakEntity<Workspace>,
    vault: Entity<VaultModel>,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

/// Um item de menu que age na janela.
fn item(
    label: &str,
    icon: IconName,
    workspace: &WeakEntity<Workspace>,
    run: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> PopupMenuItem {
    let workspace = workspace.clone();
    PopupMenuItem::new(t(label))
        .icon(Icon::new(icon))
        .on_click(move |_, window, cx| {
            workspace.update(cx, |this, cx| run(this, window, cx)).ok();
        })
}

fn creation_items(
    menu: PopupMenu,
    folder: Option<VaultPath>,
    workspace: &WeakEntity<Workspace>,
) -> PopupMenu {
    let in_folder = folder.clone();
    menu.item(item(
        "menu.new_note",
        IconName::FilePlus,
        workspace,
        move |this, window, cx| this.prompt_new_note(Some(in_folder.clone()), window, cx),
    ))
    .item(item(
        "menu.new_folder",
        IconName::FolderPlus,
        workspace,
        move |this, window, cx| this.prompt_new_folder(Some(folder.clone()), window, cx),
    ))
}

fn row_menu(menu: PopupMenu, row: &Row, workspace: &WeakEntity<Workspace>) -> PopupMenu {
    let path = row.path.clone();
    let is_dir = row.is_dir;
    let menu = if is_dir {
        creation_items(menu, Some(path.clone()), workspace)
    } else {
        let (open, split) = (path.clone(), path.clone());
        menu.item(item(
            "menu.open",
            IconName::FileText,
            workspace,
            move |this, window, cx| this.open_note(&open, false, window, cx),
        ))
        .item(item(
            "menu.open_split",
            IconName::Columns2,
            workspace,
            move |this, window, cx| this.open_note(&split, true, window, cx),
        ))
    };
    let (rename, reveal, delete) = (path.clone(), path.clone(), path);
    menu.separator()
        .item(item(
            "menu.rename",
            IconName::Pencil,
            workspace,
            move |this, window, cx| this.prompt_rename(rename.clone(), is_dir, window, cx),
        ))
        .item(item(
            "menu.reveal",
            IconName::ExternalLink,
            workspace,
            move |this, _, cx| this.reveal(&reveal, cx),
        ))
        .separator()
        .item(
            item(
                "menu.delete",
                IconName::Delete,
                workspace,
                move |this, window, cx| this.confirm_delete(delete.clone(), is_dir, window, cx),
            )
            .danger(),
        )
}

impl FileTree {
    pub fn new(context: &PanelContext, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&context.vault, |_, _, cx| cx.notify());
        Self {
            workspace: context.workspace.clone(),
            vault: context.vault.clone(),
            scroll: UniformListScrollHandle::new(),
            _subscription: subscription,
        }
    }

    fn toggle(&mut self, path: &VaultPath, cx: &mut Context<Self>) {
        self.vault.update(cx, |vault, cx| {
            if !vault.expanded.remove(path) {
                vault.expanded.insert(path.clone());
            }
            cx.notify();
        });
        self.workspace
            .update(cx, |this, cx| this.expanded_changed(cx))
            .ok();
    }

    fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.vault.update(cx, |vault, cx| {
            vault.expanded.clear();
            cx.notify();
        });
        self.workspace
            .update(cx, |this, cx| this.expanded_changed(cx))
            .ok();
    }

    fn render_row(
        &self,
        index: usize,
        row: &Row,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (hover, muted) = (theme.accent, theme.muted_foreground);
        let workspace = self.workspace.clone();
        let menu_row = row.clone();
        let clicked = row.clone();
        let chevron = if row.expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let icon = match (row.is_dir, row.expanded) {
            (true, true) => IconName::FolderOpen,
            (true, false) => IconName::Folder,
            (false, _) => IconName::FileText,
        };
        div()
            .id(("file-row", index))
            .h_flex()
            .w_full()
            .h(px(ROW_HEIGHT))
            .px_1()
            .child(
                div()
                    .h_flex()
                    .size_full()
                    .gap_1p5()
                    .pl(px(6. + INDENT * row.depth as f32))
                    .pr_2()
                    .rounded(theme.radius)
                    .hover(|style| style.bg(hover))
                    .when(active, |this| this.bg(hover))
                    .child(div().w(px(14.)).flex_none().when(row.is_dir, |this| {
                        this.child(Icon::new(chevron).size(px(14.)).text_color(muted))
                    }))
                    .child(Icon::new(icon).size(px(15.)).text_color(muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(row.label.clone())),
                    ),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if clicked.is_dir {
                    this.toggle(&clicked.path, cx);
                } else {
                    let split = event.modifiers().secondary(cx);
                    this.workspace
                        .update(cx, |workspace, cx| {
                            workspace.open_note(&clicked.path, split, window, cx)
                        })
                        .ok();
                }
            }))
            .context_menu(move |menu, _, _| row_menu(menu, &menu_row, &workspace))
            .into_any_element()
    }
}

impl Render for FileTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vault = self.vault.read(cx);
        let name = vault.name().unwrap_or_default();
        let rows = visible_rows(&vault.tree, &vault.expanded);
        let active = vault.active.clone();
        let theme = cx.theme();
        let muted = theme.muted_foreground;

        let new_note = self.workspace.clone();
        let new_folder = self.workspace.clone();
        let header = div()
            .h_flex()
            .h(px(36.))
            .flex_none()
            .gap_0p5()
            .pl_3()
            .pr_1p5()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_semibold()
                    .child(SharedString::from(name)),
            )
            .child(
                Button::new("tree-new-note")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::FilePlus))
                    .tooltip(t("menu.new_note"))
                    .on_click(move |_, window, cx| {
                        new_note
                            .update(cx, |this, cx| this.prompt_new_note(None, window, cx))
                            .ok();
                    }),
            )
            .child(
                Button::new("tree-new-folder")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::FolderPlus))
                    .tooltip(t("menu.new_folder"))
                    .on_click(move |_, window, cx| {
                        new_folder
                            .update(cx, |this, cx| this.prompt_new_folder(None, window, cx))
                            .ok();
                    }),
            )
            .child(
                Button::new("tree-collapse")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::ChevronsDownUp))
                    .tooltip(t("sidebar.collapse_all"))
                    .on_click(cx.listener(|this, _, _, cx| this.collapse_all(cx))),
            );

        let empty = rows.is_empty();
        // A linha a mais, vazia, é onde se abre o menu da raiz do vault.
        let count = rows.len() + 1;
        let list = uniform_list(
            "file-tree",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|index| match rows.get(index) {
                        Some(row) => {
                            let selected = active.as_ref() == Some(&row.path);
                            this.render_row(index, row, selected, cx)
                        }
                        None => {
                            let workspace = this.workspace.clone();
                            div()
                                .id("file-root")
                                .w_full()
                                .h(px(ROW_HEIGHT))
                                .context_menu(move |menu, _, _| {
                                    creation_items(menu, None, &workspace)
                                })
                                .into_any_element()
                        }
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1();

        div()
            .v_flex()
            .size_full()
            .child(header)
            .when(empty, |this| {
                this.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_color(muted)
                        .child(t("sidebar.empty")),
                )
            })
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use scriba_core::vault::VaultPath;

    use super::super::fs::Node;
    use super::visible_rows;

    fn node(path: &str, children: Vec<Node>) -> Node {
        Node {
            path: VaultPath::new(path).unwrap(),
            is_dir: !path.ends_with(".md"),
            children,
        }
    }

    #[test]
    fn only_expanded_folders_show_their_children() {
        let tree = [
            node("p", vec![node("p/q", vec![node("p/q/n.md", vec![])])]),
            node("a.md", vec![]),
        ];
        let labels = |expanded: &[&str]| {
            let expanded = expanded
                .iter()
                .map(|path| VaultPath::new(path).unwrap())
                .collect();
            visible_rows(&tree, &expanded)
                .iter()
                .map(|row| format!("{}{}", "-".repeat(row.depth), row.label))
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&[]), ["p", "a"]);
        assert_eq!(labels(&["p/q"]), ["p", "a"]);
        assert_eq!(labels(&["p", "p/q"]), ["p", "-q", "--n", "a"]);
    }
}
