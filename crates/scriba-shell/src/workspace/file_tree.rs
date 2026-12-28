//! A árvore de arquivos da barra lateral. É uma vista registrada como qualquer
//! outra: sabe do vault pelo [`VaultModel`] e age pela janela.

use crate::theme::metrics::TextCaption as _;
use std::collections::BTreeSet;
use std::path::Path;

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::chrome::icon_button;
use super::file_kinds::{FileKinds, file_kinds};
use super::fs::Node;
use super::panels::{PanelContext, VaultModel};
use super::store::VaultStore;
use super::{empty_state, primary_command};
use crate::app;
use crate::i18n::t;

use crate::theme::metrics::{
    CANVAS_LINE_HEIGHT, ICON_BUTTON, SPACE_0P5, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3,
    STANDALONE_ICON, TREE_CHEVRON, TREE_ICON, TREE_ICON_GAP, TREE_INDENT, TREE_PADDING,
    TREE_ROW_HEIGHT as ROW_HEIGHT, TREE_TEXT,
};

/// Favoritos que cabem sem rolar.
const FAVORITES_SHOWN: f32 = 8.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub path: VaultPath,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
    pub label: String,
    /// Notas dentro da pasta, em qualquer nível.
    pub notes: usize,
}

/// Quantas notas há dentro de `node`, em qualquer nível.
fn notes_in(node: &Node) -> usize {
    node.children
        .iter()
        .map(|child| if child.is_dir { notes_in(child) } else { 1 })
        .sum()
}

/// As linhas visíveis, na ordem em que aparecem.
pub(crate) fn visible_rows(
    tree: &[Node],
    expanded: &BTreeSet<VaultPath>,
    kinds: &FileKinds,
) -> Vec<Row> {
    fn walk(
        nodes: &[Node],
        depth: usize,
        (expanded, kinds): (&BTreeSet<VaultPath>, &FileKinds),
        out: &mut Vec<Row>,
    ) {
        for node in nodes {
            let open = node.is_dir && expanded.contains(&node.path);
            out.push(Row {
                path: node.path.clone(),
                depth,
                is_dir: node.is_dir,
                expanded: open,
                label: node.label(kinds).to_owned(),
                notes: if node.is_dir { notes_in(node) } else { 0 },
            });
            if open {
                walk(&node.children, depth + 1, (expanded, kinds), out);
            }
        }
    }
    let mut out = Vec::new();
    walk(tree, 0, (expanded, kinds), &mut out);
    out
}

pub(crate) struct FileTree {
    workspace: WeakEntity<Workspace>,
    vault: Entity<VaultModel>,
    store: Entity<VaultStore>,
    scroll: UniformListScrollHandle,
    _subscriptions: [Subscription; 2],
}

/// Uma nota ou pasta sendo arrastada para outra pasta.
#[derive(Clone)]
pub(super) struct DraggedEntry {
    pub path: VaultPath,
    pub is_dir: bool,
    label: SharedString,
}

impl Render for DraggedEntry {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_3()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_sm()
            .child(self.label.clone())
    }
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

fn new_note_item(
    menu: PopupMenu,
    folder: Option<VaultPath>,
    workspace: &WeakEntity<Workspace>,
) -> PopupMenu {
    menu.item(item(
        "menu.new_note",
        IconName::FilePlus,
        workspace,
        move |this, window, cx| this.prompt_new_note(Some(folder.clone()), window, cx),
    ))
}

fn creation_items(
    menu: PopupMenu,
    folder: Option<VaultPath>,
    workspace: &WeakEntity<Workspace>,
) -> PopupMenu {
    new_note_item(menu, folder.clone(), workspace).item(item(
        "menu.new_folder",
        IconName::FolderPlus,
        workspace,
        move |this, window, cx| this.prompt_new_folder(Some(folder.clone()), window, cx),
    ))
}

fn favorite_item(
    path: &VaultPath,
    favorite: bool,
    workspace: &WeakEntity<Workspace>,
) -> PopupMenuItem {
    let path = path.clone();
    let (label, icon) = if favorite {
        ("menu.favorite.remove", IconName::StarOff)
    } else {
        ("menu.favorite.add", IconName::Star)
    };
    item(label, icon, workspace, move |this, _, cx| {
        this.toggle_favorite(&path, cx)
    })
}

fn row_menu(
    menu: PopupMenu,
    row: &Row,
    favorite: bool,
    workspace: &WeakEntity<Workspace>,
) -> PopupMenu {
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
            move |this, window, cx| this.go_to_note(&open, false, window, cx),
        ))
        .item(item(
            "menu.open_split",
            IconName::Columns2,
            workspace,
            move |this, window, cx| this.go_to_note(&split, true, window, cx),
        ))
        .item(favorite_item(&path, favorite, workspace))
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
        let subscriptions = [
            cx.observe(&context.vault, |_, _, cx| cx.notify()),
            cx.observe(&context.store, |_, _, cx| cx.notify()),
        ];
        Self {
            workspace: context.workspace.clone(),
            vault: context.vault.clone(),
            store: context.store.clone(),
            scroll: UniformListScrollHandle::new(),
            _subscriptions: subscriptions,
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

    /// Solta `path` na pasta `folder` (`None` é a raiz do vault).
    fn drop_into(
        &mut self,
        path: &VaultPath,
        folder: Option<VaultPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.move_into(path, folder.as_ref(), window, cx)
            })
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
        let (hover, muted, link) = (theme.accent, theme.muted_foreground, theme.link);
        let (foreground, secondary) = (theme.foreground, theme.secondary_foreground);
        let workspace = self.workspace.clone();
        let standalone = self.vault.read(cx).mode.is_standalone();
        let favorite = self.store.read(cx).is_favorite(&row.path);
        let menu_row = row.clone();
        let clicked = row.clone();
        let dragged = DraggedEntry {
            path: row.path.clone(),
            is_dir: row.is_dir,
            label: row.label.clone().into(),
        };
        let folder = row.is_dir.then(|| row.path.clone());
        let chevron = if row.expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let icon = match (row.is_dir, row.expanded) {
            (true, true) => IconName::FolderOpen,
            (true, false) => IconName::Folder,
            (false, _) => file_kinds(cx).icon(&row.path),
        };
        let count = (row.is_dir && row.notes > 0).then(|| {
            div()
                .flex_none()
                .text_caption()
                .font_normal()
                .text_color(muted)
                .child(row.notes.to_string())
        });
        div()
            .id(("file-row", index))
            .h_flex()
            .w_full()
            .h(app::zoomed(cx, ROW_HEIGHT))
            .child(
                div()
                    .h_flex()
                    .size_full()
                    .gap(app::zoomed(cx, TREE_ICON_GAP))
                    .pl(app::zoomed(
                        cx,
                        TREE_PADDING + TREE_INDENT * row.depth as f32,
                    ))
                    .pr(app::zoomed(cx, TREE_PADDING))
                    .rounded(theme.radius)
                    .text_color(if row.is_dir { foreground } else { secondary })
                    .hover(|style| style.bg(hover))
                    .when(active, |this| {
                        this.bg(hover).text_color(foreground).font_semibold()
                    })
                    // O avulso não tem subpastas: sem a coluna da seta, a nota
                    // alinha com a pasta de cima.
                    .when(!standalone, |this| {
                        this.child(div().w(app::zoomed(cx, TREE_CHEVRON)).flex_none().when(
                            row.is_dir,
                            |this| {
                                this.child(
                                    Icon::new(chevron)
                                        .size(app::zoomed(cx, TREE_CHEVRON))
                                        .text_color(muted),
                                )
                            },
                        ))
                    })
                    .child(
                        Icon::new(icon)
                            .size(app::zoomed(cx, TREE_ICON))
                            .text_color(if active && !row.is_dir { link } else { muted }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(row.label.clone())),
                    )
                    .children(count),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if clicked.is_dir {
                    this.toggle(&clicked.path, cx);
                } else {
                    let split = event.modifiers().secondary(cx);
                    this.workspace
                        .update(cx, |workspace, cx| {
                            workspace.go_to_note(&clicked.path, split, window, cx)
                        })
                        .ok();
                }
            }))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .when_some(folder, |this, folder| {
                this.drag_over::<DraggedEntry>(move |style, _, _, _| style.bg(hover))
                    .on_drop(
                        cx.listener(move |this, dragged: &DraggedEntry, window, cx| {
                            cx.stop_propagation();
                            this.drop_into(&dragged.path, Some(folder.clone()), window, cx);
                        }),
                    )
            })
            .context_menu(move |menu, _, _| {
                if standalone {
                    return new_note_item(menu, None, &workspace);
                }
                row_menu(menu, &menu_row, favorite, &workspace)
            })
            .into_any_element()
    }
}

impl FileTree {
    /// As notas marcadas com estrela, acima da árvore.
    fn render_favorites(&self, active: Option<&VaultPath>, cx: &mut Context<Self>) -> Option<Div> {
        let favorites = self.store.read(cx).favorites().to_vec();
        if favorites.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let (hover, muted, secondary, foreground, radius) = (
            theme.accent,
            theme.muted_foreground,
            theme.secondary_foreground,
            theme.foreground,
            theme.radius,
        );
        let kinds = file_kinds(cx);
        let rows = favorites.into_iter().enumerate().map(|(index, path)| {
            let selected = active == Some(&path);
            let workspace = self.workspace.clone();
            let (clicked, menu_path) = (path.clone(), path.clone());
            div()
                .id(("favorite-row", index))
                .debug_selector(|| format!("favorite-{path}"))
                .h_flex()
                .w_full()
                .h(app::zoomed(cx, ROW_HEIGHT))
                .flex_none()
                .gap(app::zoomed(cx, TREE_ICON_GAP))
                .pl(app::zoomed(cx, TREE_PADDING + TREE_CHEVRON + TREE_ICON_GAP))
                .pr(app::zoomed(cx, TREE_PADDING))
                .rounded(radius)
                .text_color(secondary)
                .hover(|style| style.bg(hover))
                .when(selected, |this| {
                    this.bg(hover).text_color(foreground).font_semibold()
                })
                .child(
                    Icon::new(IconName::Star)
                        .size(app::zoomed(cx, TREE_ICON))
                        .text_color(muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(SharedString::from(kinds.display_name(&path).to_owned())),
                )
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    let split = event.modifiers().secondary(cx);
                    this.workspace
                        .update(cx, |workspace, cx| {
                            workspace.go_to_note(&clicked, split, window, cx)
                        })
                        .ok();
                }))
                .context_menu(move |menu, _, _| {
                    menu.item(favorite_item(&menu_path, true, &workspace))
                })
        });
        Some(
            div()
                .v_flex()
                .flex_none()
                .gap_px()
                .child(section_label(t("sidebar.favorites"), cx))
                .child(
                    div()
                        .id("favorites")
                        .v_flex()
                        .gap_px()
                        .max_h(app::zoomed(cx, ROW_HEIGHT * FAVORITES_SHOWN))
                        .overflow_y_scroll()
                        .children(rows),
                ),
        )
    }
}

/// O rótulo de uma seção da barra lateral: "Favoritos", "Notas".
fn section_label(text: SharedString, cx: &App) -> Div {
    div()
        .flex_none()
        .pt(app::zoomed(cx, SPACE_2P5))
        .pb(app::zoomed(cx, SPACE_1))
        .pl(app::zoomed(cx, SPACE_3))
        .pr(app::zoomed(cx, SPACE_2P5))
        .text_caption()
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// No modo avulso, a pasta do arquivo acima das notas, em mono.
fn folder_row(root: &Path, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .debug_selector(|| "tree-standalone-folder".to_owned())
        .h_flex()
        .gap(app::zoomed(cx, TREE_ICON_GAP))
        .px(app::zoomed(cx, SPACE_2P5))
        .pt(app::zoomed(cx, SPACE_2))
        .pb(app::zoomed(cx, SPACE_1P5))
        .text_caption()
        .text_color(theme.muted_foreground)
        .child(Icon::new(IconName::FolderOpen).size(app::zoomed(cx, STANDALONE_ICON)))
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .child(root.display().to_string()),
        )
}

impl Render for FileTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vault = self.vault.read(cx);
        let rows = visible_rows(&vault.tree, &vault.expanded, &file_kinds(cx));
        let active = vault.active.clone();
        let standalone = vault.mode.is_standalone();
        let folder = vault
            .fs
            .as_ref()
            .filter(|_| standalone)
            .map(|fs| fs.root().to_owned());
        let favorites = self.render_favorites(active.as_ref(), cx);

        let new_note = self.workspace.clone();
        let new_folder = self.workspace.clone();
        let header = div()
            .h_flex()
            .h(app::zoomed(cx, crate::theme::HEADER_HEIGHT))
            .flex_none()
            .gap(app::zoomed(cx, SPACE_0P5))
            .pl(app::zoomed(cx, 14.))
            .pr(app::zoomed(cx, SPACE_1P5))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_semibold()
                    .child(t("view.files")),
            )
            .child(
                icon_button(
                    "tree-new-note",
                    IconName::FilePlus,
                    ICON_BUTTON,
                    16.,
                    false,
                    cx,
                )
                .tooltip(t("menu.new_note"))
                .on_click(move |_, window, cx| {
                    new_note
                        .update(cx, |this, cx| this.prompt_new_note(None, window, cx))
                        .ok();
                }),
            )
            .when(!standalone, |this| {
                this.child(
                    icon_button(
                        "tree-new-folder",
                        IconName::FolderPlus,
                        ICON_BUTTON,
                        16.,
                        false,
                        cx,
                    )
                    .tooltip(t("menu.new_folder"))
                    .on_click(move |_, window, cx| {
                        new_folder
                            .update(cx, |this, cx| this.prompt_new_folder(None, window, cx))
                            .ok();
                    }),
                )
            })
            // O modo avulso não tem subpastas: só "Nova nota".
            .when(!standalone, |this| {
                this.child(
                    icon_button(
                        "tree-collapse",
                        IconName::ChevronsDownUp,
                        ICON_BUTTON,
                        16.,
                        false,
                        cx,
                    )
                    .tooltip(t("sidebar.collapse_all"))
                    .on_click(cx.listener(|this, _, _, cx| this.collapse_all(cx))),
                )
            });
        let folder = folder.map(|root| folder_row(&root, cx));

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
                                .h(app::zoomed(cx, ROW_HEIGHT))
                                .context_menu(move |menu, _, _| {
                                    if standalone {
                                        return new_note_item(menu, None, &workspace);
                                    }
                                    creation_items(menu, None, &workspace)
                                })
                                .into_any_element()
                        }
                    })
                    // 1 px entre as linhas, como no canvas.
                    .map(|row| div().pb_px().child(row).into_any_element())
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1();

        let label = (favorites.is_some() && !empty).then(|| section_label(t("sidebar.notes"), cx));
        div()
            .v_flex()
            .size_full()
            .text_size(app::zoomed(cx, TREE_TEXT))
            .child(header)
            .when(empty, |this| {
                this.child(
                    empty_state(
                        IconName::FileText,
                        t("sidebar.empty.title"),
                        t("sidebar.empty.text"),
                        None,
                        cx,
                    )
                    .child(div().mt(app::zoomed(cx, SPACE_2)).child(
                        primary_command(
                            "tree-empty-new",
                            IconName::Plus,
                            "note.new",
                            "cmd.note_new",
                            &self.workspace,
                            cx,
                        ),
                    )),
                )
            })
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .px(app::zoomed(cx, SPACE_1P5))
                    // 1 px entre rótulos, favoritos e árvore, como no canvas.
                    .gap_px()
                    .children(folder)
                    .children(favorites)
                    .children(label)
                    .child(
                        // Soltar fora de uma pasta leva para a raiz.
                        div()
                            .id("file-tree-root")
                            .v_flex()
                            .flex_1()
                            .min_h_0()
                            .on_drop(cx.listener(|this, dragged: &DraggedEntry, window, cx| {
                                this.drop_into(&dragged.path, None, window, cx)
                            }))
                            .child(list),
                    ),
            )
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
            visible_rows(&tree, &expanded, &Default::default())
                .iter()
                .map(|row| format!("{}{}", "-".repeat(row.depth), row.label))
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&[]), ["p", "a"]);
        assert_eq!(labels(&["p/q"]), ["p", "a"]);
        assert_eq!(labels(&["p", "p/q"]), ["p", "-q", "--n", "a"]);
    }
}
