//! As tags do vault em árvore, com um campo para filtrar pelo nome; abrir uma
//! mostra as subtags e as notas que a têm, cinco por vez.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::SystemTime;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::links::TagCount;
use scriba_core::vault::VaultPath;

use scriba_shell::app::zoomed;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command_after;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::*;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::chrome::icon_button;
use scriba_shell::workspace::file_kinds::file_kinds;
use scriba_shell::workspace::index::VaultIndex;
use scriba_shell::workspace::panel_parts::{command_button, empty_state, field, header};
use scriba_shell::workspace::panels::{PanelContext, Placement, ViewSpec, register_view};

pub(crate) fn register(cx: &mut Registrar) {
    register_view(
        cx,
        ViewSpec {
            id: "tags",
            title_key: "view.tags",
            icon: IconName::Tag,
            placement: Placement::Left,
            rail: false,
            build: |context, window, cx| cx.new(|cx| Tags::new(context, window, cx)).into(),
        },
    );
    register_command_after(
        cx,
        "view.search",
        Command::new("view.tags", "cmd.tags", &[], |w, window, cx| {
            w.open_view("tags", window, cx)
        }),
    );
}

/// Notas mostradas por vez sob uma tag aberta.
const STEP: usize = 5;

pub(crate) struct Tags {
    workspace: WeakEntity<Workspace>,
    index: Entity<VaultIndex>,
    filter: Entity<InputState>,
    /// Em ordem de árvore: cada tag logo antes das suas subtags.
    tags: Vec<TagCount>,
    /// Abertas, em minúsculas, com as notas (as editadas por último primeiro)
    /// e quantas delas aparecem.
    open: BTreeMap<String, (Vec<VaultPath>, usize)>,
    /// Já abriu as tags do começo: a primeira e as que têm subtags.
    seeded: bool,
    _subscriptions: [Subscription; 2],
}

/// A ordem de árvore: em cada nível, as tags com mais notas primeiro, depois
/// pelo nome; cada subtag logo abaixo da sua.
fn order(name: &str, counts: &HashMap<String, usize>) -> Vec<(Reverse<usize>, String)> {
    let name = name.to_lowercase();
    let ends = name.match_indices('/').map(|(end, _)| end);
    ends.chain([name.len()])
        .map(|end| {
            let prefix = &name[..end];
            let segment = prefix.rsplit('/').next().unwrap_or(prefix);
            let count = counts.get(prefix).copied().unwrap_or(0);
            (Reverse(count), segment.to_owned())
        })
        .collect()
}

/// `name` é `parent` ou fica dentro dela.
fn within(name: &str, parent: &str) -> bool {
    name == parent
        || name
            .strip_prefix(parent)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Uma tag aparece quando todas as que a contêm estão abertas.
fn visible(name: &str, open: &BTreeSet<String>) -> bool {
    let name = name.to_lowercase();
    name.match_indices('/')
        .all(|(end, _)| open.contains(&name[..end]))
}

/// Com filtro, aparecem as tags cujo nome o contém e as que as contêm.
fn kept(name: &str, filter: &str, tags: &[TagCount]) -> bool {
    let name = name.to_lowercase();
    tags.iter().any(|tag| {
        let other = tag.name.to_lowercase();
        within(&other, &name) && other.contains(filter)
    })
}

impl Tags {
    pub fn new(context: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(t("tags.filter")));
        let subscriptions = [
            cx.observe(&context.index, |this, _, cx| this.refresh(cx)),
            cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            workspace: context.workspace.clone(),
            index: context.index.clone(),
            filter,
            tags: Vec::new(),
            open: BTreeMap::new(),
            seeded: false,
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let mut tags = self.index.read(cx).data().links.tags();
        let counts = tags
            .iter()
            .map(|tag| (tag.name.to_lowercase(), tag.count))
            .collect();
        tags.sort_by_cached_key(|tag| order(&tag.name, &counts));
        self.tags = tags;
        if !self.seeded && !self.tags.is_empty() {
            self.seeded = true;
            let first = self.tags[0].name.to_lowercase();
            let parents = self.tags.iter().filter_map(|tag| {
                let name = tag.name.to_lowercase();
                name.rsplit_once('/').map(|(parent, _)| parent.to_owned())
            });
            for key in std::iter::once(first).chain(parents) {
                self.open.insert(key, (Vec::new(), STEP));
            }
        }
        let open: Vec<String> = self.open.keys().cloned().collect();
        for key in open {
            let notes = self.notes(&key, cx);
            if let Some((shown, _)) = self.open.get_mut(&key) {
                *shown = notes;
            }
        }
        cx.notify();
    }

    /// As notas com a tag `key` que não estão em nenhuma subtag, as editadas
    /// por último primeiro, pelas datas que o índice guarda.
    fn notes(&self, key: &str, cx: &App) -> Vec<VaultPath> {
        let data = self.index.read(cx).data();
        let children: Vec<VaultPath> = self
            .tags
            .iter()
            .filter(|tag| {
                let name = tag.name.to_lowercase();
                name != key && within(&name, key)
            })
            .flat_map(|tag| data.links.notes_with_tag(&tag.name))
            .collect();
        let mut notes: Vec<(Option<SystemTime>, VaultPath)> = data
            .links
            .notes_with_tag(key)
            .into_iter()
            .filter(|path| !children.contains(path))
            .map(|path| (data.meta(&path).and_then(|meta| meta.modified()), path))
            .collect();
        notes.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        notes.into_iter().map(|(_, path)| path).collect()
    }

    fn toggle(&mut self, name: &str, cx: &mut Context<Self>) {
        let key = name.to_lowercase();
        if self.open.remove(&key).is_none() {
            let notes = self.notes(&key, cx);
            self.open.insert(key, (notes, STEP));
        }
        cx.notify();
    }

    fn show_more(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some((_, shown)) = self.open.get_mut(key) {
            *shown += STEP;
        }
        cx.notify();
    }

    fn render_tag(&self, index: usize, tag: &TagCount, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (hover, muted) = (theme.accent, theme.muted_foreground);
        let key = tag.name.to_lowercase();
        let open = self.open.contains_key(&key);
        // Realçada é a tag aberta que lista notas; a que só abre subtags, não.
        let listing = self
            .open
            .get(&key)
            .is_some_and(|(notes, _)| !notes.is_empty());
        let parent = self
            .tags
            .iter()
            .any(|other| other.name.to_lowercase().starts_with(&format!("{key}/")));
        let depth = tag.name.matches('/').count() as f32;
        let last = tag.name.rsplit('/').next().unwrap_or(&tag.name).to_owned();
        let name = tag.name.clone();
        let chevron = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        div()
            .id(("tag", index))
            .debug_selector(move || format!("tag-{index}"))
            .h_flex()
            .w_full()
            .h(zoomed(cx, PANEL_ROW))
            .flex_none()
            .gap(zoomed(cx, SPACE_1P5))
            .pl(zoomed(cx, SPACE_2 + TREE_INDENT * depth))
            .pr(zoomed(cx, SPACE_2P5))
            .rounded(theme.radius)
            .hover(move |style| style.bg(hover))
            .when(listing, |this| this.bg(hover).font_semibold())
            .child(
                div()
                    .w(zoomed(cx, TREE_CHEVRON))
                    .flex_none()
                    .when(open || parent, |this| {
                        this.child(
                            Icon::new(chevron)
                                .size(zoomed(cx, TREE_CHEVRON))
                                .text_color(muted),
                        )
                    }),
            )
            .child(div().flex_none().text_color(muted).child("#"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(last)),
            )
            .child(
                div()
                    .flex_none()
                    .text_caption()
                    .font_normal()
                    .text_color(muted)
                    .child(SharedString::from(tag.count.to_string())),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(&name, cx)))
            .into_any_element()
    }

    /// As notas da tag aberta `key` e, se faltam, a linha de "Mostrar mais".
    fn render_notes(&self, key: &str, depth: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some((notes, shown)) = self.open.get(key) else {
            return Vec::new();
        };
        let theme = cx.theme();
        let (hover, muted) = (theme.accent, theme.muted_foreground);
        let indent = zoomed(cx, TAG_NOTE_INDENT + TREE_INDENT * depth as f32);
        let line = |id: ElementId| {
            div()
                .id(id)
                .h_flex()
                .w_full()
                .h(zoomed(cx, PANEL_SUBROW))
                .flex_none()
                .gap(zoomed(cx, TREE_ICON_GAP))
                .pl(indent)
                .pr(zoomed(cx, SPACE_2P5))
                .rounded(theme.radius)
                .text_size(zoomed(cx, TEXT_SMALL))
                .hover(move |style| style.bg(hover))
        };
        let kinds = file_kinds(cx);
        let mut rows: Vec<AnyElement> = notes
            .iter()
            .take(*shown)
            .map(|path| {
                let open = path.clone();
                line(ElementId::Name(format!("tagged-{key}-{path}").into()))
                    .text_color(theme.secondary_foreground)
                    .child(
                        Icon::new(IconName::FileText)
                            .size(zoomed(cx, 14.))
                            .text_color(muted),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(kinds.display_name(path).to_owned())),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.workspace
                            .update(cx, |workspace, cx| {
                                workspace.go_to_note(&open, false, window, cx)
                            })
                            .ok();
                    }))
                    .into_any_element()
            })
            .collect();
        let rest = notes.len().saturating_sub(*shown);
        if rest > 0 {
            let more = key.to_owned();
            rows.push(
                line(ElementId::Name(format!("tag-more-{key}").into()))
                    .text_color(muted)
                    .child(tf("tags.more", &[("count", &rest.to_string())]))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_more(&more, cx)))
                    .into_any_element(),
            );
        }
        rows
    }
}

impl Render for Tags {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filter = self.filter.read(cx).value().trim().to_lowercase();
        let open: BTreeSet<String> = self.open.keys().cloned().collect();
        let shown: Vec<TagCount> = self
            .tags
            .iter()
            .filter(|tag| match filter.is_empty() {
                true => visible(&tag.name, &open),
                false => kept(&tag.name, &filter, &self.tags),
            })
            .cloned()
            .collect();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, tag) in shown.iter().enumerate() {
            rows.push(self.render_tag(index, tag, cx));
            let depth = tag.name.matches('/').count();
            rows.extend(self.render_notes(&tag.name.to_lowercase(), depth, cx));
        }
        let empty = self.tags.is_empty();
        let collapse = icon_button(
            "tags-collapse",
            IconName::ChevronsDownUp,
            ICON_BUTTON,
            16.,
            false,
            cx,
        )
        .tooltip(t("tags.collapse"))
        .on_click(cx.listener(|this, _, _, cx| {
            this.open.clear();
            cx.notify();
        }));
        div()
            .v_flex()
            .size_full()
            .text_size(zoomed(cx, TREE_TEXT))
            .line_height(relative(CANVAS_LINE_HEIGHT))
            .child(header(t("view.tags"), cx).child(collapse))
            .child(
                div()
                    .id("tags")
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(zoomed(cx, SPACE_2))
                    .pb(zoomed(cx, SPACE_3))
                    .gap(zoomed(cx, SPACE_2))
                    .when(!empty, |this| {
                        this.child(field(&self.filter, IconName::ListFilter, FIELD_HEIGHT, cx))
                    })
                    .when(empty, |this| {
                        this.child(empty_state(
                            IconName::Tag,
                            t("tags.empty.title"),
                            t("tags.empty.text"),
                            Some(
                                command_button(
                                    "tags-empty-new",
                                    "note.new",
                                    "cmd.note_new",
                                    &self.workspace,
                                    cx,
                                )
                                .into_any_element(),
                            ),
                            cx,
                        ))
                    })
                    .child(div().v_flex().gap_px().children(rows)),
            )
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use std::collections::{BTreeSet, HashMap};

    use scriba_core::links::TagCount;

    use super::{kept, order, visible};

    #[test]
    fn subtags_follow_their_parent_and_bigger_tags_come_first() {
        let counts: HashMap<String, usize> =
            [("a", 2), ("a/z", 1), ("a/y", 1), ("b", 5), ("a-b", 2)]
                .map(|(name, count)| (name.to_owned(), count))
                .into();
        let mut names = ["a-b", "a/z", "A", "b", "a/y"];
        names.sort_by_cached_key(|name| order(name, &counts));
        assert_eq!(names, ["b", "A", "a/y", "a/z", "a-b"]);
        assert!(visible("a", &BTreeSet::new()));
        assert!(!visible("A/z", &BTreeSet::new()));
        assert!(visible("A/z", &BTreeSet::from(["a".to_owned()])));
    }

    #[test]
    fn the_filter_keeps_matches_and_the_tags_above_them() {
        let tags: Vec<TagCount> = ["projeto", "projeto/lancamento", "vendas"]
            .map(|name| TagCount {
                name: name.into(),
                count: 1,
            })
            .into();
        assert!(kept("projeto", "lanc", &tags));
        assert!(kept("projeto/lancamento", "lanc", &tags));
        assert!(!kept("vendas", "lanc", &tags));
        assert!(!kept("projeto/lancamento", "proj-x", &tags));
    }
}
