//! Barra de ferramentas, legenda e rodapé.

use super::*;
use crate::theme::metrics::TextCaption as _;

impl GraphView {
    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let primary = cx.theme().primary;
        let muted = cx.theme().muted_foreground;
        // Ligado tem contorno: só o fundo mal se distingue no tema escuro.
        let toggle = |id: &'static str, key: &str, on: bool| {
            Button::new(id)
                .debug_selector(move || id.to_owned())
                .ghost()
                .xsmall()
                .label(t(key))
                .selected(on)
                .border_1()
                .border_color(if on {
                    primary.opacity(0.7)
                } else {
                    transparent_black()
                })
        };
        let field = |id: &'static str, input: &Entity<InputState>, width: f32, icon: IconName| {
            div()
                .debug_selector(move || id.to_owned())
                .w(px(width))
                .child(
                    Input::new(input)
                        .xsmall()
                        .prefix(Icon::new(icon).xsmall().text_color(muted))
                        .cleanable(true),
                )
        };
        let caption = |key: &str| div().px_1().text_caption().text_color(muted).child(t(key));
        let tab = |id: &'static str, label: SharedString| {
            Tab::new()
                .debug_selector(move || id.to_owned())
                .label(label)
        };
        let view = cx.entity().downgrade();

        let modes = TabBar::new("graph-mode")
            .segmented()
            .xsmall()
            .selected_index(usize::from(self.mode == Mode::Tasks))
            .child(tab("graph-notes", t("graph.mode.notes")))
            .child(tab("graph-tasks", t("graph.mode.tasks")))
            .on_click({
                let view = view.clone();
                move |index, _, cx| {
                    let mode = [Mode::Notes, Mode::Tasks][(*index).min(1)];
                    view.update(cx, |this, cx| this.set_mode(mode, cx)).ok();
                }
            });
        let mut bar = h_flex()
            .flex_wrap()
            .gap_1()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_none().child(modes))
            .child(div().w_2())
            .child(field(
                "graph-field-search",
                &self.text,
                170.,
                IconName::Search,
            ))
            .child(field("graph-field-tag", &self.tag, 120., IconName::Tag))
            .child(field(
                "graph-field-folder",
                &self.folder,
                120.,
                IconName::Folder,
            ));
        bar = match self.mode {
            Mode::Notes => {
                const COLORS: [ColorBy; 3] = [ColorBy::None, ColorBy::Folder, ColorBy::Tag];
                let colors = TabBar::new("graph-color")
                    .segmented()
                    .xsmall()
                    .selected_index(
                        COLORS
                            .iter()
                            .position(|&by| by == self.color_by)
                            .unwrap_or(0),
                    )
                    .child(tab("graph-color-none", t("graph.color.none")))
                    .child(tab("graph-color-folder", t("graph.color.folder")))
                    .child(tab("graph-color-tag", t("graph.color.tag")))
                    .on_click({
                        let view = view.clone();
                        move |index, _, cx| {
                            let by = COLORS[(*index).min(2)];
                            view.update(cx, |this, cx| this.set_color_by(by, cx)).ok();
                        }
                    });
                let depth = self.local.then(|| {
                    let hops = TabBar::new("graph-hops")
                        .segmented()
                        .xsmall()
                        .selected_index(self.hops.clamp(1, 3) - 1)
                        .child(tab("graph-hops-1", "1".into()))
                        .child(tab("graph-hops-2", "2".into()))
                        .child(tab("graph-hops-3", "3".into()))
                        .on_click({
                            let view = view.clone();
                            move |index, _, cx| {
                                let hops = *index + 1;
                                view.update(cx, |this, cx| this.set_local(true, hops, cx))
                                    .ok();
                            }
                        });
                    h_flex()
                        .flex_none()
                        .child(caption("graph.depth"))
                        .child(hops)
                });
                bar.child(
                    toggle("graph-ghosts", "graph.ghosts", self.ghosts).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.ghosts = !this.ghosts;
                            this.invalidate(cx);
                        },
                    )),
                )
                .child(
                    toggle("graph-tags", "graph.tags", self.tags)
                        .on_click(cx.listener(|this, _, _, cx| this.set_tags(!this.tags, cx))),
                )
                .child(
                    toggle("graph-properties", "graph.properties", self.properties).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.properties = !this.properties;
                            this.invalidate(cx);
                        }),
                    ),
                )
                .child(toggle("graph-local", "graph.local", self.local).on_click(
                    cx.listener(|this, _, _, cx| this.set_local(!this.local, this.hops, cx)),
                ))
                .children(depth)
                .child(
                    h_flex()
                        .flex_none()
                        .child(caption("graph.color"))
                        .child(colors),
                )
            }
            Mode::Tasks => bar.child(toggle("graph-done", "graph.done", self.done).on_click(
                cx.listener(|this, _, _, cx| {
                    this.done = !this.done;
                    this.invalidate(cx);
                }),
            )),
        };
        bar.child(div().flex_1())
            .children(self.pinned.contains(&true).then(|| {
                Button::new("graph-release")
                    .debug_selector(|| "graph-release".into())
                    .ghost()
                    .xsmall()
                    .label(t("graph.release"))
                    .on_click(cx.listener(|this, _, _, cx| this.release_all(cx)))
            }))
            .child(
                Button::new("graph-reorganize")
                    .debug_selector(|| "graph-reorganize".into())
                    .ghost()
                    .xsmall()
                    .label(t("graph.reorganize"))
                    .on_click(cx.listener(|this, _, _, cx| this.reorganize(cx))),
            )
            .child(
                Button::new("graph-fit")
                    .debug_selector(|| "graph-fit".into())
                    .ghost()
                    .xsmall()
                    .icon(IconName::Maximize)
                    .tooltip(t("graph.fit"))
                    .on_click(cx.listener(|this, _, _, cx| this.refilter(cx))),
            )
    }

    /// A legenda no canto: os grupos das notas, ou os desenhos das tarefas.
    pub(super) fn legend(&self, cx: &App) -> Option<AnyElement> {
        if self.data.nodes.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let panel = v_flex()
            .debug_selector(|| "graph-legend".into())
            .absolute()
            .left_2()
            .bottom_2()
            .max_w(px(300.))
            .gap_0p5()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background.opacity(0.9))
            .text_caption()
            .text_color(theme.muted_foreground);
        let row = |mark: AnyElement, text: SharedString| {
            h_flex()
                .gap_1p5()
                .child(mark)
                .child(div().truncate().child(text))
        };
        if self.mode == Mode::Tasks {
            let (ink, danger) = (theme.muted_foreground, theme.danger);
            let rows = [
                (Sample::Depends, "graph.legend.depends"),
                (Sample::Subtask, "graph.legend.subtask"),
                (Sample::Blocked, "graph.legend.blocked"),
                (Sample::Cycle, "graph.legend.cycle"),
                (Sample::Done, "graph.legend.done"),
            ];
            return Some(
                panel
                    .children(rows.map(|(sample, key)| row(sample.draw(ink, danger), t(key))))
                    .into_any_element(),
            );
        }
        if self.data.groups.is_empty() {
            return None;
        }
        let colors = group_colors(theme);
        let hidden = self.data.groups.len().saturating_sub(LEGEND_LIMIT);
        Some(
            panel
                .children(self.data.groups.iter().take(LEGEND_LIMIT).map(|name| {
                    let swatch = div()
                        .size_2()
                        .flex_none()
                        .rounded_full()
                        .bg(colors[stable_slot(name, GROUP_COLORS)]);
                    row(swatch.into_any_element(), name.clone().into())
                }))
                .children((hidden > 0).then(|| SharedString::from(format!("+{hidden}"))))
                .into_any_element(),
        )
    }

    pub(super) fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let counts = tf(
            "graph.counts",
            &[
                ("nodes", &self.data.nodes.len().to_string()),
                ("edges", &self.data.edges.len().to_string()),
            ],
        );
        let hint = match self.mode {
            Mode::Notes => "graph.hint.notes",
            Mode::Tasks => "graph.hint.tasks",
        };
        h_flex()
            .gap_3()
            .px_3()
            .py_1()
            .border_t_1()
            .border_color(theme.border)
            .text_caption()
            .text_color(theme.muted_foreground)
            .child(div().flex_none().text_color(theme.foreground).child(counts))
            // Contagem de um lado, instruções do outro.
            .child(div().flex_1())
            .child(match &self.notice {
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
                            .on_click(
                                cx.listener(|this, _, window, cx| this.undo_link(window, cx)),
                            ),
                    )
                    .into_any_element(),
                None => div().truncate().child(t(hint)).into_any_element(),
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
            Mode::Tasks => self.services.scan.read(cx).is_ready(),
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
