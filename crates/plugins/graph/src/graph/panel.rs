//! O painel fixo no alto à direita ("Exibição" nas notas, "Legenda" nas
//! tarefas), o controle de zoom e a contagem nos cantos de baixo.

use super::*;
use scriba_shell::app::zoomed;
use scriba_shell::theme::metrics::{
    GRAPH_COLOR_ROW, GRAPH_CORNER, GRAPH_INSET, GRAPH_PANEL, GRAPH_PANEL_ROW, GRAPH_ZOOM_VALUE,
    RADIUS_LG, SMALL_ICON_BUTTON, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_4, TEXT_BODY,
    TEXT_SMALL,
};
use scriba_shell::workspace::chrome::{icon_button, segmented, switch};

/// O que um clique no painel muda na vista.
type Change = fn(&mut GraphView, &mut Context<GraphView>);

impl GraphView {
    /// Uma opção de exibição: o rótulo inteiro e o interruptor; a linha toda
    /// é o clique.
    fn option(
        &self,
        id: &'static str,
        key: &str,
        on: bool,
        change: Change,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .id(id)
            .debug_selector(move || id.to_owned())
            .h(zoomed(cx, GRAPH_PANEL_ROW))
            .gap(zoomed(cx, SPACE_2P5))
            .text_size(zoomed(cx, TEXT_BODY))
            .text_color(if on {
                theme.foreground
            } else {
                theme.secondary_foreground
            })
            .cursor_pointer()
            .child(div().flex_1().child(t(key)))
            .child(switch(on, cx))
            .on_click(cx.listener(move |this, _, _, cx| change(this, cx)))
    }

    fn divider(cx: &App) -> Div {
        div()
            .h(px(1.))
            .my(zoomed(cx, SPACE_1P5))
            .bg(cx.theme().border)
    }

    /// Uma linha de rótulo e controle ("Cor por", "Profundidade").
    fn labelled(key: &str, height: f32, control: impl IntoElement, cx: &App) -> Div {
        h_flex()
            .h(zoomed(cx, height))
            .gap(zoomed(cx, SPACE_2P5))
            .text_size(zoomed(cx, TEXT_BODY))
            .text_color(cx.theme().secondary_foreground)
            .child(div().flex_1().child(t(key)))
            .child(control)
    }

    pub(super) fn display_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let title = match self.mode {
            Mode::Notes => "graph.display",
            Mode::Tasks => "graph.legend",
        };
        let chevron = if self.panel {
            IconName::ChevronUp
        } else {
            IconName::ChevronDown
        };
        let header = h_flex()
            .id("graph-display")
            .debug_selector(|| "graph-display".into())
            .gap(zoomed(cx, SPACE_2))
            .when(self.panel, |header| header.mb(zoomed(cx, SPACE_1)))
            .cursor_pointer()
            .child(
                div()
                    .flex_1()
                    .text_size(zoomed(cx, TEXT_BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(title)),
            )
            .child(
                h_flex()
                    .size(zoomed(cx, 22.))
                    .justify_center()
                    .text_color(theme.muted_foreground)
                    .child(Icon::new(chevron).size(zoomed(cx, 14.))),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.panel = !this.panel;
                cx.notify();
            }));
        let panel = v_flex()
            .absolute()
            .top(zoomed(cx, GRAPH_INSET))
            .right(zoomed(cx, GRAPH_INSET))
            .w(zoomed(cx, GRAPH_PANEL))
            .py(px(14.))
            .px(zoomed(cx, SPACE_4))
            .gap(zoomed(cx, SPACE_1))
            .rounded(zoomed(cx, RADIUS_LG))
            .border_1()
            .border_color(theme.input)
            .bg(theme.popover)
            // O painel não é do grafo: cliques nele não chegam aos nós.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .max_h_full()
            .overflow_hidden()
            .child(header);
        if !self.panel {
            return panel;
        }
        match self.mode {
            Mode::Notes => self.notes_options(panel, cx),
            Mode::Tasks => panel
                .child(self.task_legend(cx))
                .child(Self::divider(cx))
                .child(self.option(
                    "graph-done",
                    "graph.done",
                    self.done,
                    |this, cx| {
                        this.done = !this.done;
                        this.invalidate(cx);
                    },
                    cx,
                )),
        }
    }

    fn notes_options(&self, panel: Div, cx: &mut Context<Self>) -> Div {
        let view = cx.entity().downgrade();
        const COLORS: [ColorBy; 3] = [ColorBy::None, ColorBy::Folder, ColorBy::Tag];
        let colors = segmented(
            "graph-color",
            vec![
                ("graph-color-none".into(), t("graph.color.none")),
                ("graph-color-folder".into(), t("graph.color.folder")),
                ("graph-color-tag".into(), t("graph.color.tag")),
            ],
            COLORS.iter().position(|&by| by == self.color_by),
            {
                let view = view.clone();
                move |index, _, cx| {
                    let by = COLORS[index.min(2)];
                    view.update(cx, |this, cx| this.set_color_by(by, cx)).ok();
                }
            },
            cx,
        );
        // A profundidade só vale no modo local; fora dele, diz como ligar.
        let depth = if self.local {
            segmented(
                "graph-hops",
                (1..=3)
                    .map(|hops| (format!("graph-hops-{hops}"), hops.to_string().into()))
                    .collect(),
                Some(self.hops.clamp(1, 3) - 1),
                move |index, _, cx| {
                    view.update(cx, |this, cx| this.set_local(true, index + 1, cx))
                        .ok();
                },
                cx,
            )
            .into_any_element()
        } else {
            div()
                .text_size(zoomed(cx, TEXT_SMALL))
                .child(t("graph.depth.off"))
                .into_any_element()
        };
        panel
            .debug_selector(|| "graph-panel".into())
            .child(self.option(
                "graph-ghosts",
                "graph.ghosts",
                self.ghosts,
                |this, cx| {
                    this.ghosts = !this.ghosts;
                    this.invalidate(cx);
                },
                cx,
            ))
            .child(self.option(
                "graph-tags",
                "graph.tags",
                self.tags,
                |this, cx| this.set_tags(!this.tags, cx),
                cx,
            ))
            .child(self.option(
                "graph-properties",
                "graph.properties",
                self.properties,
                |this, cx| {
                    this.properties = !this.properties;
                    this.invalidate(cx);
                },
                cx,
            ))
            .child(self.option(
                "graph-local",
                "graph.local",
                self.local,
                |this, cx| this.set_local(!this.local, this.hops, cx),
                cx,
            ))
            .child(
                Self::labelled("graph.depth", GRAPH_PANEL_ROW, depth, cx)
                    .when(!self.local, |row| {
                        row.text_color(cx.theme().muted_foreground)
                    }),
            )
            .child(Self::divider(cx))
            .child(Self::labelled("graph.color", GRAPH_COLOR_ROW, colors, cx))
            .child(Self::divider(cx))
            .child(self.shapes_legend(cx))
            .children(self.group_legend(cx))
    }

    /// "− 100% +", no canto de baixo à direita.
    pub(super) fn zoom_corner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let step = |id: &'static str, icon: IconName, factor: f32, cx: &mut Context<Self>| {
            icon_button(id, icon, SMALL_ICON_BUTTON, 14., false, cx)
                .debug_selector(move || id.to_owned())
                .on_click(cx.listener(move |this, _, _, cx| this.zoom(factor, None, cx)))
        };
        let percent = format!("{}%", (self.camera.zoom * 100.).round());
        h_flex()
            .absolute()
            .right(zoomed(cx, GRAPH_INSET))
            .bottom(zoomed(cx, GRAPH_INSET))
            // O canto não é do grafo: cliques nele não chegam aos nós.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .h(zoomed(cx, GRAPH_CORNER))
            .px(zoomed(cx, SPACE_1))
            .gap(px(2.))
            .rounded(zoomed(cx, RADIUS_LG))
            .border_1()
            .border_color(theme.input)
            .bg(theme.popover)
            .child(step("graph-zoom-out", IconName::Minus, 0.8, cx))
            .child(
                div()
                    .w(zoomed(cx, GRAPH_ZOOM_VALUE))
                    .text_center()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .child(percent),
            )
            .child(step("graph-zoom-in", IconName::Plus, 1.25, cx))
    }

    /// "nós · ligações", no canto de baixo à esquerda.
    pub(super) fn counts(&self, cx: &App) -> impl IntoElement {
        div()
            .debug_selector(|| "graph-counts".into())
            .absolute()
            .left(zoomed(cx, GRAPH_INSET))
            .bottom(zoomed(cx, GRAPH_INSET))
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(cx.theme().secondary_foreground)
            .child(tf(
                "graph.counts",
                &[
                    ("nodes", &self.data.nodes.len().to_string()),
                    ("edges", &self.data.edges.len().to_string()),
                ],
            ))
    }
}
