//! Barra de ferramentas, legendas e rodapé.

use super::*;
use scriba_shell::app::zoomed;
use scriba_shell::keycaps::hints_bar;
use scriba_shell::theme::metrics::{
    CANVAS_LINE_HEIGHT, GRAPH_CARD_CHECK, GRAPH_FIELD, GRAPH_FILTER, GRAPH_INSET,
    GRAPH_LEGEND_MARK, GRAPH_LEGEND_ROW, GRAPH_SEARCH, GRAPH_SEGMENT, GRAPH_TOOLBAR,
    HINTS_BAR_INSET, ICON_BUTTON, SEGMENT_TEXT, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, TEXT_SMALL,
};
use scriba_shell::ui::check::check_box;
use scriba_shell::views::header::icon_text_button;
use scriba_shell::workspace::chrome::{icon_button, segmented_sized};
use scriba_shell::workspace::panel_parts::field;

impl GraphView {
    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let filter = |id: &'static str, input: &Entity<InputState>, width: f32, icon: IconName| {
            div()
                .debug_selector(move || id.to_owned())
                .flex_none()
                .w(zoomed(cx, width))
                .child(field(input, icon, GRAPH_FIELD, cx).cleanable(true))
        };
        let mut tabs = vec![("graph-notes".into(), t("graph.mode.notes"))];
        if has_task_mode(cx) {
            tabs.push(("graph-tasks".into(), t("graph.mode.tasks")));
        }
        let modes = segmented_sized(
            "graph-mode",
            tabs,
            Some(usize::from(self.mode == Mode::Tasks)),
            move |index, _, cx| {
                let mode = [Mode::Notes, Mode::Tasks][index.min(1)];
                view.update(cx, |this, cx| this.set_mode(mode, cx)).ok();
            },
            (GRAPH_SEGMENT, SEGMENT_TEXT),
            cx,
        );
        let filtered = self.has_filter(cx);
        h_flex()
            .flex_none()
            .h(zoomed(cx, GRAPH_TOOLBAR))
            .px(zoomed(cx, GRAPH_INSET))
            .gap(zoomed(cx, SPACE_2P5))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(modes)
            .child(div().w(zoomed(cx, SPACE_1P5)))
            .child(filter(
                "graph-field-search",
                &self.text,
                GRAPH_SEARCH,
                IconName::Search,
            ))
            .child(filter(
                "graph-field-tag",
                &self.tag,
                GRAPH_FILTER,
                IconName::Tag,
            ))
            .child(filter(
                "graph-field-folder",
                &self.folder,
                GRAPH_FILTER,
                IconName::Folder,
            ))
            .child(
                scriba_shell::views::header::text_button(
                    "graph-clear-filters",
                    t("graph.clear_filters"),
                    cx,
                )
                .debug_selector(|| "graph-clear-filters".into())
                .when(!filtered, |button| button.opacity(0.45))
                .on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx))),
            )
            .child(div().flex_1())
            // Nas notas, só quando há algum preso.
            .children(
                (self.mode == Mode::Tasks || self.pinned.contains(&true)).then(|| {
                    icon_text_button("graph-release", IconName::Pin, t("graph.release"), cx)
                        .debug_selector(|| "graph-release".into())
                        .on_click(cx.listener(|this, _, _, cx| this.release_all(cx)))
                }),
            )
            .child(
                icon_text_button(
                    "graph-reorganize",
                    IconName::RefreshCw,
                    t("graph.reorganize"),
                    cx,
                )
                .debug_selector(|| "graph-reorganize".into())
                .on_click(cx.listener(|this, _, _, cx| this.reorganize(cx))),
            )
            .child(
                icon_text_button("graph-fit", IconName::Scan, t("graph.fit"), cx)
                    .debug_selector(|| "graph-fit".into())
                    .on_click(cx.listener(|this, _, _, cx| this.refilter(cx))),
            )
            .child(
                icon_button(
                    "graph-fullscreen",
                    IconName::Maximize,
                    ICON_BUTTON,
                    16.,
                    false,
                    cx,
                )
                .tooltip(t("graph.fullscreen"))
                .on_click(|_, window, _| window.toggle_fullscreen()),
            )
    }

    /// Uma linha de legenda: o desenho numa coluna de 22 px e o texto.
    fn legend_row(mark: impl IntoElement, text: SharedString, cx: &App) -> Div {
        h_flex()
            .min_h(zoomed(cx, GRAPH_LEGEND_ROW))
            .py(px(3.))
            .gap(zoomed(cx, SPACE_2P5))
            .line_height(relative(CANVAS_LINE_HEIGHT))
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(cx.theme().secondary_foreground)
            .child(
                h_flex()
                    .flex_none()
                    .justify_center()
                    .w(zoomed(cx, GRAPH_LEGEND_MARK))
                    .child(mark),
            )
            .child(div().flex_1().min_w_0().child(text))
    }

    /// Os desenhos do grafo de notas: nota atual, nota, tag e nota que falta.
    pub(super) fn shapes_legend(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let dot = |size: f32, color: Hsla| div().size(px(size)).rounded_full().bg(color);
        let tag = diamond_sample(theme.secondary_foreground);
        let ghost = div()
            .size(px(10.))
            .rounded_full()
            .border_1()
            .border_dashed()
            .border_color(theme.muted_foreground);
        v_flex()
            .gap(zoomed(cx, SPACE_1))
            .debug_selector(|| "graph-shapes".into())
            .child(Self::legend_row(
                dot(12., theme.ring),
                t("graph.legend.current"),
                cx,
            ))
            .child(Self::legend_row(
                dot(10., note_ink(theme, false)),
                t("graph.legend.note"),
                cx,
            ))
            .child(Self::legend_row(tag, t("graph.legend.tag"), cx))
            .child(Self::legend_row(ghost, t("graph.legend.ghost"), cx))
    }

    /// As cores dos grupos, quando o grafo é colorido por pasta ou tag.
    pub(super) fn group_legend(&self, cx: &App) -> Option<AnyElement> {
        if self.data.nodes.is_empty() || self.data.groups.is_empty() {
            return None;
        }
        let colors = group_colors(cx.theme());
        let hidden = self.data.groups.len().saturating_sub(LEGEND_LIMIT);
        Some(
            v_flex()
                .gap(zoomed(cx, SPACE_1))
                .debug_selector(|| "graph-legend".into())
                .children(self.data.groups.iter().take(LEGEND_LIMIT).map(|name| {
                    let swatch = div()
                        .size(px(10.))
                        .rounded_full()
                        .bg(colors[stable_slot(name, GROUP_COLORS)]);
                    Self::legend_row(swatch, name.clone().into(), cx)
                }))
                .children(
                    (hidden > 0).then(|| {
                        Self::legend_row(div(), SharedString::from(format!("+{hidden}")), cx)
                    }),
                )
                .into_any_element(),
        )
    }

    /// A legenda das tarefas: as duas setas, cadeado, ciclo e concluída.
    pub(super) fn task_legend(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let icon = |name: IconName, color: Hsla| Icon::new(name).size(px(14.)).text_color(color);
        let ink = theme.muted_foreground;
        v_flex()
            .gap(zoomed(cx, SPACE_1))
            .debug_selector(|| "graph-legend".into())
            .child(Self::legend_row(
                arrow_sample(false, ink),
                t("graph.legend.depends"),
                cx,
            ))
            .child(Self::legend_row(
                arrow_sample(true, ink),
                t("graph.legend.subtask"),
                cx,
            ))
            .child(Self::legend_row(
                icon(IconName::Lock, theme.warning),
                t("graph.legend.blocked"),
                cx,
            ))
            .child(Self::legend_row(
                icon(IconName::RefreshCw, theme.danger),
                t("graph.legend.cycle"),
                cx,
            ))
            .child(Self::legend_row(
                check_box(GRAPH_CARD_CHECK, true, false, cx),
                t("graph.legend.done"),
                cx,
            ))
    }

    pub(super) fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let hint = match self.mode {
            Mode::Notes => "graph.hint.notes",
            Mode::Tasks => "graph.hint.tasks",
        };
        hints_bar(HINTS_BAR_INSET, cx).child(match &self.notice {
            Some(Notice::Error(text)) => div()
                .debug_selector(|| "graph-notice".into())
                .truncate()
                .text_color(theme.danger)
                .child(text.clone())
                .into_any_element(),
            Some(Notice::Linked { text, .. }) => h_flex()
                .debug_selector(|| "graph-notice".into())
                .gap_2()
                .min_w_0()
                .text_color(theme.foreground)
                .child(div().truncate().child(text.clone()))
                .child(
                    Button::new("graph-undo")
                        .debug_selector(|| "graph-undo".into())
                        .ghost()
                        .xsmall()
                        .label(t("graph.undo"))
                        .on_click(cx.listener(|this, _, window, cx| this.undo_link(window, cx))),
                )
                .into_any_element(),
            // Nas tarefas, a frase começa pela tecla que liga as duas.
            None => h_flex()
                .gap(zoomed(cx, SPACE_2))
                .min_w_0()
                .when(self.mode == Mode::Tasks, |this| {
                    this.child(scriba_shell::keycaps::footer_keys(["Shift"], cx))
                })
                .child(div().truncate().child(t(hint)))
                .into_any_element(),
        })
    }

    pub(super) fn has_filter(&self, cx: &App) -> bool {
        let filter = self.filter(cx);
        [&filter.text, &filter.tag, &filter.folder]
            .iter()
            .any(|value| !value.trim().is_empty())
    }

    pub(super) fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [&self.text, &self.tag, &self.folder] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.refilter(cx);
    }

    pub(super) fn empty_message(&self, cx: &App) -> Option<SharedString> {
        if !self.data.nodes.is_empty() {
            return None;
        }
        let ready = match self.mode {
            Mode::Notes => self.index.read(cx).is_ready(),
            Mode::Tasks => self.scan.read(cx).is_ready(),
        };
        if !ready {
            return Some(t("graph.loading"));
        }
        if self.has_filter(cx) {
            return Some(t("graph.empty.filtered"));
        }
        Some(t(match self.mode {
            _ if self.local && self.mode == Mode::Notes && self.active.is_none() => {
                "graph.empty.local"
            }
            Mode::Notes => "graph.empty.notes",
            Mode::Tasks => "graph.empty.tasks",
        }))
    }
}
