//! Desenho do painel de tarefas: filtros, busca, lista e atalhos.

use super::extend::RunKey;
use super::*;
use scriba_shell::app::zoomed;
use scriba_shell::keycaps::{footer_hints, hints_bar};
use scriba_shell::theme::metrics::{
    LIST_MAX_WIDTH, SPACE_1, SPACE_3, SPACE_8, TASK_HINTS_INSET, TASK_SEARCH_WIDTH, TASK_TAG_WIDTH,
    VIEW_HEADER_BOTTOM, VIEW_TAB_HEIGHT,
};
use scriba_shell::workspace::chrome::segmented;
use scriba_shell::workspace::field;

/// Teclas do rodapé e o que cada uma faz.
const SHORTCUTS: [(&[&str], &str); 5] = [
    (&["↑", "↓"], "tasks.key.select"),
    (&["key.space"], "tasks.key.done"),
    (&["Enter"], "tasks.key.open"),
    (&["E"], "tasks.key.edit"),
    (&["D"], "tasks.key.dates"),
];

impl Render for TaskPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.today != host::today(cx) {
            self.rebuild(cx);
        }
        let editing = self.renaming.is_some();
        let list = if self.rows.is_empty() {
            self.render_empty(cx).into_any_element()
        } else {
            list(
                self.list.clone(),
                cx.processor(|this, index: usize, _, cx| this.render_row(index, cx)),
            )
            .size_full()
            .into_any_element()
        };
        let list = div()
            .size_full()
            .px(zoomed(cx, SPACE_8))
            .pt(zoomed(cx, SPACE_1))
            .child(
                div()
                    .size_full()
                    .max_w(zoomed(cx, LIST_MAX_WIDTH))
                    .mx_auto()
                    .child(list),
            );
        let dates = self.dates.take().map(|editor| {
            let element = self.render_dates(&editor, cx).into_any_element();
            self.dates = Some(editor);
            element
        });
        v_flex()
            .size_full()
            .text_sm()
            .child(self.render_header(cx))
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
                            .on_action(cx.listener(|this, run: &RunKey, window, cx| {
                                let action = extend::registered(cx)
                                    .into_iter()
                                    .find(|action| action.id == run.id);
                                if let Some((action, task)) = action.zip(this.selected_task()) {
                                    this.run_action(action, &task, None, window, cx);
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
            // Os atalhos só valem havendo linha para agir.
            .when(!self.rows.is_empty(), |this| {
                this.child(self.render_footer(cx))
            })
    }
}

impl TaskPanel {
    /// O cabeçalho: título com o resumo, o agrupamento, as abas de filtro e os
    /// campos de busca.
    fn render_header(&self, cx: &mut Context<Self>) -> Div {
        let filters = FILTERS
            .iter()
            .zip(self.filter_badges())
            .enumerate()
            .map(|(index, ((filter, key), badge))| {
                let filter = *filter;
                let badge = badge.map(|count| pill(count, filter == Filter::Overdue, cx));
                filter_tab(("filter", index), t(key), badge, self.filter == filter, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)))
            })
            .collect::<Vec<_>>();
        let groups = GROUPS
            .iter()
            .map(|(group_by, key)| (format!("task-group-{group_by:?}"), t(key)))
            .collect();
        let chosen = GROUPS
            .iter()
            .position(|(group_by, _)| *group_by == self.group_by);
        let panel = cx.entity().downgrade();
        let pick = move |index: usize, _: &mut Window, cx: &mut App| {
            panel
                .update(cx, |panel, cx| panel.set_group_by(GROUPS[index].0, cx))
                .ok();
        };
        let search = |selector: &'static str, state, icon, width: f32| {
            div()
                .debug_selector(move || selector.into())
                .flex_none()
                .w(zoomed(cx, width))
                .child(field(state, icon, VIEW_TAB_HEIGHT, cx))
        };
        header(VIEW_HEADER_BOTTOM, cx)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                title_row(t("tasks.title"), Some(self.summary(cx)), cx)
                    .child(div().flex_1())
                    .child(caption(t("tasks.group"), cx))
                    .child(segmented("task-group", groups, chosen, pick, cx)),
            )
            .child(
                h_flex()
                    .gap(zoomed(cx, SPACE_3))
                    .child(h_flex().gap(zoomed(cx, SPACE_1)).children(filters))
                    .child(div().flex_1())
                    .child(search(
                        "task-field-search",
                        &self.text,
                        IconName::Search,
                        TASK_SEARCH_WIDTH,
                    ))
                    .child(search(
                        "task-field-tag",
                        &self.tag,
                        IconName::Tag,
                        TASK_TAG_WIDTH,
                    )),
            )
    }

    /// "12 abertas, 2 atrasadas"; sem tarefas no vault, "nenhuma no vault".
    fn summary(&self, cx: &App) -> SharedString {
        let [open, _, _, overdue, ..] = self.counts;
        if open == 0 && task_facts::shown_tasks(self.scan.read(cx)).next().is_none() {
            return t("tasks.summary.none");
        }
        let count = |key: &str, count: usize| {
            let form = if count == 1 { "one" } else { "other" };
            tf(&format!("{key}.{form}"), &[("count", &count.to_string())])
        };
        let open = count("tasks.summary.open", open);
        match overdue {
            0 => open,
            _ => format!("{open}, {}", count("tasks.summary.overdue", overdue)).into(),
        }
    }

    /// Atalhos do rodapé, desenhados como teclas; os das ações vêm no fim.
    fn render_footer(&self, cx: &App) -> Div {
        let extra = extend::registered(cx)
            .into_iter()
            .filter_map(|action| action.key.map(|key| key.hint));
        let hints: Vec<_> = SHORTCUTS.into_iter().chain(extra).collect();
        hints_bar(TASK_HINTS_INSET, cx).child(footer_hints(&hints, cx))
    }
}
