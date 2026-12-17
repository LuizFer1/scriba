//! Painel de exibição (opções e legenda) e o controle de zoom no canto.

use super::*;
use crate::theme::metrics::TextCaption as _;
use gpui_kit::component::switch::Switch;

impl GraphView {
    /// Uma opção de exibição: interruptor com o rótulo por inteiro.
    fn option(
        &self,
        id: &'static str,
        key: &str,
        on: bool,
        change: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().downgrade();
        div().debug_selector(move || id.to_owned()).child(
            Switch::new(id)
                .checked(on)
                .label(t(key))
                .on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| change(this, cx)).ok();
                }),
        )
    }

    fn segments<const N: usize>(
        &self,
        id: &'static str,
        selected: usize,
        labels: [(&'static str, SharedString); N],
        pick: impl Fn(&mut Self, usize, &mut Context<Self>) + 'static,
        cx: &Context<Self>,
    ) -> TabBar {
        let view = cx.entity().downgrade();
        labels.into_iter().fold(
            TabBar::new(id)
                .segmented()
                .xsmall()
                .selected_index(selected)
                .on_click(move |index, _, cx| {
                    view.update(cx, |this, cx| pick(this, *index, cx)).ok();
                }),
            |bar, (tab_id, label)| {
                bar.child(
                    Tab::new()
                        .debug_selector(move || tab_id.to_owned())
                        .label(label),
                )
            },
        )
    }

    pub(super) fn display_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.panel {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        let caption = |key: &str| div().text_caption().text_color(muted).child(t(key));
        let mut panel = v_flex()
            .debug_selector(|| "graph-panel".into())
            .absolute()
            .top_2()
            .right_2()
            .w(px(280.))
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            // O painel não é do grafo: cliques nele não chegam aos nós.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .max_h_full()
            .overflow_hidden();
        panel = match self.mode {
            Mode::Notes => {
                const COLORS: [ColorBy; 3] = [ColorBy::None, ColorBy::Folder, ColorBy::Tag];
                let colors = self.segments(
                    "graph-color",
                    COLORS
                        .iter()
                        .position(|&by| by == self.color_by)
                        .unwrap_or(0),
                    [
                        ("graph-color-none", t("graph.color.none")),
                        ("graph-color-folder", t("graph.color.folder")),
                        ("graph-color-tag", t("graph.color.tag")),
                    ],
                    |this, index, cx| this.set_color_by(COLORS[index.min(2)], cx),
                    cx,
                );
                let hops = self.segments(
                    "graph-hops",
                    self.hops.clamp(1, 3) - 1,
                    [
                        ("graph-hops-1", "1".into()),
                        ("graph-hops-2", "2".into()),
                        ("graph-hops-3", "3".into()),
                    ],
                    |this, index, cx| this.set_local(true, index + 1, cx),
                    cx,
                );
                panel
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
                    .children(
                        self.local
                            .then(|| h_flex().gap_2().child(caption("graph.depth")).child(hops)),
                    )
                    .child(h_flex().gap_2().child(caption("graph.color")).child(colors))
            }
            Mode::Tasks => panel.child(self.option(
                "graph-done",
                "graph.done",
                self.done,
                |this, cx| {
                    this.done = !this.done;
                    this.invalidate(cx);
                },
                cx,
            )),
        };
        // Nas tarefas a legenda é fixa, fora do painel.
        let legend = (self.mode == Mode::Notes)
            .then(|| self.legend(cx))
            .flatten();
        Some(panel.children(legend).into_any_element())
    }

    /// A legenda das tarefas, sempre à vista no canto de baixo à esquerda.
    pub(super) fn fixed_legend(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.mode != Mode::Tasks {
            return None;
        }
        let legend = self.legend(cx)?;
        let theme = cx.theme();
        Some(
            div()
                .absolute()
                .left_2()
                .bottom_2()
                .p_2()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.background.opacity(0.9))
                .child(legend)
                .into_any_element(),
        )
    }

    /// Zoom e a contagem "nós · ligações", no canto de baixo.
    pub(super) fn zoom_corner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let counts = tf(
            "graph.counts",
            &[
                ("nodes", &self.data.nodes.len().to_string()),
                ("edges", &self.data.edges.len().to_string()),
            ],
        );
        let step = |id: &'static str, icon: IconName, factor: f32, cx: &mut Context<Self>| {
            Button::new(id)
                .debug_selector(move || id.to_owned())
                .ghost()
                .xsmall()
                .icon(icon)
                .on_click(cx.listener(move |this, _, _, cx| this.zoom(factor, None, cx)))
        };
        h_flex()
            .absolute()
            .right_2()
            .bottom_2()
            // O canto não é do grafo: cliques nele não chegam aos nós.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .gap_1()
            .items_center()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background.opacity(0.9))
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(counts),
            )
            .child(step("graph-zoom-out", IconName::Minus, 0.8, cx))
            .child(step("graph-zoom-in", IconName::Plus, 1.25, cx))
    }
}
