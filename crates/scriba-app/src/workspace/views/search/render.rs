//! O desenho do painel de busca: o campo, a ajuda com o campo vazio, a
//! contagem com os filtros entendidos e os grupos de trechos.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::search::query_parts;

use super::{Group, SearchView};
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::theme::metrics::*;
use crate::workspace::chrome::icon_button;
use crate::workspace::views::{
    PreviewAt, action_button, command_button, empty_state, field, header, label, with_preview,
};

/// "Como refinar": o exemplo, a explicação e o que um clique acrescenta ao campo.
const SYNTAX: [(&str, &str, &str); 4] = [
    ("search.syntax.phrase", "search.syntax.phrase.text", "\""),
    ("search.syntax.exclude", "search.syntax.exclude.text", "-"),
    ("search.syntax.tag", "search.syntax.tag.text", "tag:"),
    ("search.syntax.path", "search.syntax.path.text", "path:"),
];

/// O trecho com os achados no tom da busca.
fn highlighted(text: String, matches: &[Range<usize>], cx: &App) -> StyledText {
    let style = HighlightStyle {
        background_color: Some(crate::theme::found(cx)),
        color: Some(cx.theme().foreground),
        ..HighlightStyle::default()
    };
    let highlights: Vec<(Range<usize>, HighlightStyle)> = matches
        .iter()
        .filter(|range| text.get((*range).clone()).is_some())
        .map(|range| (range.clone(), style))
        .collect();
    StyledText::new(text).with_highlights(highlights)
}

/// Com reticências onde o trecho foi cortado; os destaques andam junto.
fn clipped(
    snippet: &str,
    matches: &[Range<usize>],
    start: bool,
    end: bool,
) -> (String, Vec<Range<usize>>) {
    let lead = if start { "…" } else { "" };
    let tail = if end { "…" } else { "" };
    let shifted = matches
        .iter()
        .map(|m| m.start + lead.len()..m.end + lead.len())
        .collect();
    (format!("{lead}{snippet}{tail}"), shifted)
}

impl SearchView {
    fn render_help(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme();
        let (hover, secondary, muted) = (
            theme.accent,
            theme.secondary_foreground,
            theme.muted_foreground,
        );
        let mono = theme.mono_font_family.clone();
        let mut rows = vec![
            label(t("search.refine"), cx)
                .pt(zoomed(cx, SPACE_2P5))
                .px(zoomed(cx, SPACE_2))
                .pb(zoomed(cx, SPACE_0P5))
                .into_any_element(),
        ];
        for (index, (example, text, insert)) in SYNTAX.into_iter().enumerate() {
            rows.push(
                div()
                    .id(("search-syntax", index))
                    .h_flex()
                    .h(zoomed(cx, BUTTON_HEIGHT))
                    .flex_none()
                    .px(zoomed(cx, SPACE_2))
                    .gap(zoomed(cx, SPACE_2P5))
                    .rounded(theme.radius)
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .hover(move |style| style.bg(hover))
                    .child(
                        div()
                            .w(zoomed(cx, SYNTAX_COLUMN))
                            .flex_none()
                            .font_family(mono.clone())
                            .child(t(example)),
                    )
                    .child(div().text_color(secondary).child(t(text)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let current = this.input.read(cx).value().trim_end().to_owned();
                        let query = match current.is_empty() {
                            true => insert.to_owned(),
                            false => format!("{current} {insert}"),
                        };
                        this.set_query(&query, window, cx);
                    }))
                    .into_any_element(),
            );
        }
        let searches = self.store.read(cx).session().searches.clone();
        if searches.is_empty() {
            return rows;
        }
        rows.push(
            label(t("search.recent"), cx)
                .pt(zoomed(cx, 14.))
                .px(zoomed(cx, SPACE_2))
                .pb(zoomed(cx, SPACE_0P5))
                .into_any_element(),
        );
        for (index, query) in searches.into_iter().enumerate() {
            let shown = SharedString::from(query.clone());
            rows.push(
                div()
                    .id(("search-recent", index))
                    .debug_selector(move || format!("search-recent-{index}"))
                    .h_flex()
                    .h(zoomed(cx, PANEL_ROW))
                    .flex_none()
                    .px(zoomed(cx, SPACE_2))
                    .gap(zoomed(cx, SPACE_2))
                    .rounded(theme.radius)
                    .text_color(secondary)
                    .hover(move |style| style.bg(hover))
                    .child(
                        Icon::new(IconName::Clock)
                            .size(zoomed(cx, 14.))
                            .text_color(muted),
                    )
                    .child(div().min_w_0().truncate().child(shown))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.set_query(&query, window, cx)),
                    )
                    .into_any_element(),
            );
        }
        rows
    }

    /// "Resultados: 7 em 3 notas" e os filtros reconhecidos, como etiquetas.
    fn render_count(&self, cx: &App) -> Div {
        let theme = cx.theme();
        let total: usize = self.groups.iter().map(Group::snippets).sum();
        let count = match self.groups.len() {
            1 => tf("search.count.one", &[("count", &total.to_string())]),
            notes => tf(
                "search.count",
                &[("count", &total.to_string()), ("notes", &notes.to_string())],
            ),
        };
        let chips = query_parts(&self.searched)
            .filters
            .into_iter()
            .map(|filter| {
                let path = filter
                    .trim_start_matches('-')
                    .to_lowercase()
                    .starts_with("path:");
                let icon = if path {
                    IconName::Folder
                } else {
                    IconName::Tag
                };
                div()
                    .h_flex()
                    .h(zoomed(cx, CHIP_HEIGHT))
                    .flex_none()
                    .px(zoomed(cx, SPACE_2))
                    .gap(zoomed(cx, 5.))
                    .rounded(px(RADIUS_SM))
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(theme.foreground)
                    .child(Icon::new(icon).size(zoomed(cx, 13.)))
                    .child(SharedString::from(filter.to_owned()))
            });
        div()
            .h_flex()
            .flex_wrap()
            .gap(zoomed(cx, SPACE_1P5))
            .px(zoomed(cx, SPACE_0P5))
            .text_caption()
            .text_color(theme.muted_foreground)
            .child(div().flex_1().child(count))
            .children(chips)
    }

    fn render_group(&self, index: usize, group: &Group, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (hover, muted, secondary) = (
            theme.accent,
            theme.muted_foreground,
            theme.secondary_foreground,
        );
        let path = group.hit.path.clone();
        let open = !self.collapsed.contains(&path);
        let chevron = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let folder = path
            .parent()
            .map(|folder| SharedString::from(folder.to_string()));
        let toggled = path.clone();
        let title = div()
            .id(("hit-note", index))
            .h_flex()
            .h(zoomed(cx, PANEL_ROW))
            .flex_none()
            .px(zoomed(cx, SPACE_2))
            .gap(zoomed(cx, SPACE_1P5))
            .rounded(theme.radius)
            .hover(move |style| style.bg(hover))
            .child(
                Icon::new(chevron)
                    .size(zoomed(cx, TREE_CHEVRON))
                    .text_color(muted),
            )
            .child(
                Icon::new(IconName::FileText)
                    .size(zoomed(cx, 14.))
                    .text_color(muted),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_semibold()
                    .child(highlighted(
                        path.stem().to_owned(),
                        &group.hit.title_matches,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_caption()
                    .text_color(muted)
                    .children(folder),
            )
            .child(
                div()
                    .flex_none()
                    .text_caption()
                    .text_color(muted)
                    .child(SharedString::from(group.snippets().to_string())),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(&toggled, cx)));
        let snippets: Vec<(usize, String, Vec<Range<usize>>, usize)> = match group.lines.is_empty()
        {
            true => {
                let hit = &group.hit;
                let (text, matches) = clipped(
                    &hit.snippet,
                    &hit.matches,
                    hit.clipped_start,
                    hit.clipped_end,
                );
                vec![(hit.line, text, matches, 0)]
            }
            false => group
                .lines
                .iter()
                .enumerate()
                .map(|(snippet, hit)| {
                    let (text, matches) = clipped(
                        &hit.snippet,
                        &hit.matches,
                        hit.clipped_start,
                        hit.clipped_end,
                    );
                    (hit.line, text, matches, snippet)
                })
                .collect(),
        };
        let data = self.index.read(cx).shared();
        let rows: Vec<AnyElement> = snippets
            .into_iter()
            .filter(|_| open)
            .map(|(line, text, matches, snippet)| {
                let offset = super::line_offset(&data.borrow(), &path, line);
                let selected = self.selected == Some((index, snippet));
                let id = if snippet == 0 {
                    format!("hit-{index}")
                } else {
                    format!("hit-{index}-{snippet}")
                };
                let marked = id.clone();
                let row = div().id(ElementId::Name(id.into()));
                with_preview(
                    row,
                    self.workspace.clone(),
                    path.clone(),
                    PreviewAt::Offset(offset),
                )
                .debug_selector(move || marked.clone())
                .w_full()
                .py(zoomed(cx, 5.))
                .pr(zoomed(cx, SPACE_2))
                .pl(zoomed(cx, SNIPPET_INDENT))
                .rounded(theme.radius)
                .text_size(zoomed(cx, TEXT_SMALL))
                .line_height(relative(SNIPPET_LINE_HEIGHT))
                .text_color(secondary)
                .hover(move |style| style.bg(hover))
                .when(selected, |this| this.bg(hover))
                .child(
                    div()
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(highlighted(text, &matches, cx)),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.open(index, snippet, window, cx)),
                )
                .into_any_element()
            })
            .collect();
        div().v_flex().gap_px().child(title).children(rows)
    }

    /// Sem resultado: o que foi procurado e, com pasta, a busca no vault inteiro.
    fn render_none(&self, cx: &mut Context<Self>) -> Div {
        let parts = query_parts(&self.searched);
        let terms = parts.terms.join(" ");
        let text = match (parts.paths.is_empty(), terms.is_empty()) {
            (_, true) => t("search.none.filters"),
            (true, false) => tf("search.none", &[("terms", &terms)]),
            (false, false) => tf(
                "search.none.in",
                &[("folder", &parts.paths.join(", ")), ("terms", &terms)],
            ),
        };
        let action = match parts.paths.is_empty() {
            true => command_button(
                "search-empty-open",
                "note.quick_open",
                "cmd.quick_open",
                &self.workspace,
                cx,
            ),
            false => {
                let wider = parts.without_paths.clone();
                action_button("search-wider", t("search.wider"), cx).on_click(
                    cx.listener(move |this, _, window, cx| this.set_query(&wider, window, cx)),
                )
            }
        };
        empty_state(
            IconName::Search,
            t("search.none.title"),
            text,
            Some(action),
            cx,
        )
        .debug_selector(|| "search-empty".to_owned())
    }
}

impl Render for SearchView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let typed = !self.searched.trim().is_empty();
        let found = !self.groups.is_empty();
        let groups: Vec<AnyElement> = self
            .groups
            .iter()
            .enumerate()
            .map(|(index, group)| self.render_group(index, group, cx).into_any_element())
            .collect();
        let collapse = icon_button(
            "search-collapse",
            IconName::ChevronsDownUp,
            ICON_BUTTON,
            16.,
            false,
            cx,
        )
        .tooltip(t("search.collapse"))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_all(cx)));
        div()
            .v_flex()
            .size_full()
            .text_size(zoomed(cx, TEXT_BODY))
            .line_height(relative(CANVAS_LINE_HEIGHT))
            .child(header(t("view.search"), cx).child(collapse))
            .child(
                div()
                    .id("search-results")
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(zoomed(cx, SPACE_2))
                    .pb(zoomed(cx, SPACE_3))
                    .gap(zoomed(cx, if found { SPACE_2 } else { SPACE_1P5 }))
                    .child(field(&self.input, IconName::Search, cx).cleanable(true))
                    .when(!typed, |this| this.children(self.render_help(cx)))
                    .when(typed && found, |this| this.child(self.render_count(cx)))
                    .when(typed && !found, |this| this.child(self.render_none(cx)))
                    .children(groups),
            )
    }
}
