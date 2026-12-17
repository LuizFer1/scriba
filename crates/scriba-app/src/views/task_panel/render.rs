//! Desenho do painel de tarefas: filtros, busca, lista e atalhos.

use super::*;
use crate::theme::metrics::{EMPTY_COLUMN_WIDTH, LIST_MAX_WIDTH};

/// Teclas do rodapé e o que cada uma faz; a tecla que é chave de texto vem do idioma.
const SHORTCUTS: [(Cap, &str); 6] = [
    (Cap::Literal("↑↓"), "tasks.key.select"),
    (Cap::Key("tasks.key.space"), "tasks.key.done"),
    (Cap::Literal("Enter"), "tasks.key.open"),
    (Cap::Literal("E"), "tasks.key.edit"),
    (Cap::Literal("D"), "tasks.key.dates"),
    (Cap::Literal("S"), "tasks.key.timer"),
];

/// Texto de uma tecla: igual em todo idioma, ou chave de texto do idioma.
enum Cap {
    Literal(&'static str),
    Key(&'static str),
}

impl Render for TaskPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.today != host::today(cx) {
            self.rebuild(cx);
        }
        let filters = FILTERS
            .iter()
            .zip(self.filter_badges())
            .enumerate()
            .map(|(index, ((filter, key), badge))| {
                let filter = *filter;
                self.render_tab(index, filter, key, badge, cx)
            })
            .collect::<Vec<_>>();
        let groups = GROUPS
            .iter()
            .enumerate()
            .map(|(index, (group_by, key))| {
                let group_by = *group_by;
                Button::new(("group", index))
                    .xsmall()
                    .ghost()
                    .label(t(key))
                    .selected(self.group_by == group_by)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_group_by(group_by, cx)))
            })
            .collect::<Vec<_>>();
        let editing = self.renaming.is_some();
        let list = if self.rows.is_empty() {
            self.render_empty(cx)
                .w(crate::app::zoomed(cx, EMPTY_COLUMN_WIDTH))
                .into_any_element()
        } else {
            uniform_list(
                "tasks",
                self.rows.len(),
                cx.processor(|this, range: Range<usize>, _, cx| {
                    range.map(|index| this.render_row(index, cx)).collect()
                }),
            )
            .track_scroll(&self.scroll)
            .size_full()
            .into_any_element()
        };
        let list = div()
            .size_full()
            .max_w(crate::app::zoomed(cx, LIST_MAX_WIDTH))
            .mx_auto()
            .child(list);
        let dates = self.dates.take().map(|editor| {
            let element = self.render_dates(&editor, cx).into_any_element();
            self.dates = Some(editor);
            element
        });
        v_flex()
            .size_full()
            .text_sm()
            .child(
                div()
                    .px_3()
                    .py_2()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t("tasks.title")),
            )
            .child(
                h_flex()
                    .px_2()
                    .gap_1()
                    .flex_wrap()
                    .items_center()
                    .children(filters)
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_caption()
                            .text_color(cx.theme().muted_foreground)
                            .child(t("tasks.group")),
                    )
                    .children(groups),
            )
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .debug_selector(|| "task-field-search".into())
                            .flex_1()
                            .child(Input::new(&self.text).small()),
                    )
                    .child(
                        div()
                            .debug_selector(|| "task-field-tag".into())
                            .w(px(180.))
                            .child(Input::new(&self.tag).small()),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(
                        div()
                            .id("task-list")
                            .track_focus(&self.focus)
                            .key_context(if editing { EDITING } else { LIST })
                            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| {
                                this.move_selection(false, cx)
                            }))
                            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                                this.move_selection(true, cx)
                            }))
                            .on_action(cx.listener(|this, _: &ToggleDone, window, cx| {
                                if let Some(key) = this.selected.clone() {
                                    this.apply(&key, TaskChange::Toggle, window, cx);
                                }
                            }))
                            .on_action(cx.listener(|this, _: &OpenTask, window, cx| {
                                if let Some(task) = this.selected_task() {
                                    this.open_task(&task, window, cx);
                                }
                            }))
                            .on_action(cx.listener(|this, _: &EditDescription, window, cx| {
                                if let Some(task) = this.selected_task() {
                                    this.rename(&task, window, cx);
                                }
                            }))
                            .on_action(cx.listener(|this, _: &EditDates, window, cx| {
                                if let Some(task) = this.selected_task() {
                                    this.edit_dates(&task, window, cx);
                                }
                            }))
                            .on_action(cx.listener(|this, _: &ToggleTracking, window, cx| {
                                if let Some(task) = this.selected_task() {
                                    this.toggle_tracking(&task, window, cx);
                                }
                            }))
                            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                                if this.renaming.is_some() {
                                    this.finish_rename(false, window, cx)
                                } else {
                                    this.close_dates(window, cx)
                                }
                            }))
                            .on_action(cx.listener(|this, _: &SaveDates, window, cx| {
                                this.save_dates(window, cx)
                            }))
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(list),
                    )
                    .children(dates),
            )
            .child(self.render_footer(cx))
    }
}

impl TaskPanel {
    /// Filtro como aba (botão do kit, alcançável pelo teclado); a contagem vira
    /// pílula e some quando é zero.
    fn render_tab(
        &self,
        index: usize,
        filter: Filter,
        key: &str,
        badge: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Button {
        let (danger, muted) = (cx.theme().danger, cx.theme().muted);
        let button = Button::new(("filter", index))
            .xsmall()
            .ghost()
            .label(t(key))
            .selected(self.filter == filter)
            .children(badge.map(|count| {
                div()
                    .px_1p5()
                    .rounded_full()
                    .bg(muted)
                    .text_caption()
                    .child(count.to_string())
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)));
        if filter == Filter::Overdue {
            button.text_color(danger)
        } else {
            button
        }
    }

    /// Atalhos do rodapé, desenhados como teclas.
    fn render_footer(&self, cx: &App) -> Div {
        let theme = cx.theme();
        let items = SHORTCUTS.iter().map(|(cap, label)| {
            let cap: SharedString = match cap {
                Cap::Literal(text) => (*text).into(),
                Cap::Key(key) => t(key),
            };
            h_flex()
                .gap_1()
                .items_center()
                .child(Kbd::label(cap))
                .child(t(label))
        });
        h_flex()
            .px_3()
            .py_1()
            .gap_3()
            .text_caption()
            .text_color(theme.muted_foreground)
            .border_t_1()
            .border_color(theme.border)
            .children(items)
    }
}
