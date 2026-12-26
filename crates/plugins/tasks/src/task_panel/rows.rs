//! Linhas da lista de tarefas.

use super::extend::{Look, Place, TaskAction};
use super::*;
use gpui_kit::component::Placement;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::button::ButtonCustomVariant;
use gpui_kit::component::tooltip::Tooltip;
use scriba_shell::app::zoomed;
use scriba_shell::keycaps::keys;
use scriba_shell::theme::metrics::{
    CHIP_HEIGHT, RADIUS_MD, RADIUS_SM, ROW_BUTTON, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3,
    TASK_ACTIONS_COLUMN, TASK_GROUP_HEIGHT, TASK_GROUP_TOP, TASK_INDENT, TASK_TIME_COLUMN,
    TASK_TOOLTIP_HEIGHT, TEXT_BODY, TEXT_CAPTION, TEXT_LARGE, TEXT_SMALL,
};

/// O grupo de hover de uma linha, que mostra as ações dela.
const ROW_GROUP: &str = "task-row";

/// O caminho da nota sem a extensão, com as pastas separadas por " / ".
fn note_path(task: &Task) -> String {
    let path = task.path.with_extension("");
    let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
    parts.join(" / ")
}

impl TaskPanel {
    pub(super) fn render_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        match &self.rows[index] {
            Row::Header(title, count, overdue) => {
                let theme = cx.theme();
                // A lista mede o item pela caixa: a folga de cima é padding.
                h_flex()
                    .h(zoomed(cx, TASK_GROUP_HEIGHT + TASK_GROUP_TOP))
                    .pt(zoomed(cx, TASK_GROUP_TOP))
                    .px(zoomed(cx, SPACE_3))
                    .gap(zoomed(cx, SPACE_2))
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .font_semibold()
                    .text_color(if *overdue {
                        theme.danger
                    } else {
                        theme.secondary_foreground
                    })
                    .child(div().truncate().child(title.clone()))
                    .child(
                        div()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(theme.muted_foreground)
                            .child(count.to_string()),
                    )
                    .into_any_element()
            }
            Row::Task {
                task,
                blocked,
                depth,
            } => self.render_task(index, task, *blocked, *depth, cx),
        }
    }

    pub(super) fn render_task(
        &self,
        index: usize,
        task: &Task,
        blocked: bool,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let secondary = cx.theme().secondary_foreground;
        let ring = cx.theme().ring;
        let selected = self
            .selected
            .as_ref()
            .is_some_and(|key| same_place(key, task));
        let done = !task.status.is_open();
        let actions: Vec<(TaskAction, Look)> = extend::registered(cx)
            .into_iter()
            .filter(|action| action.place == Place::Row)
            .map(|action| (action, (action.look)(task, cx)))
            .collect();
        let running = actions.iter().any(|(_, look)| look.running);
        let rename = self
            .renaming
            .as_ref()
            .filter(|rename| same_place(&rename.key, task))
            .map(|rename| rename.input.clone());
        let overdue = task.fields.due.is_some_and(|due| !done && due < self.today);
        let due_color = if overdue {
            cx.theme().danger
        } else {
            secondary
        };
        let lang = scriba_shell::i18n::language();
        let due = task
            .fields
            .due
            .or(task.fields.scheduled)
            .map(|date| labels::due_label(lang, date, self.today));
        let (description, tags) = labels::split_tags(&task.description, &task.tags);
        let toggle = {
            let task = task.clone();
            cx.listener(move |this: &mut Self, _: &bool, window, cx| {
                cx.stop_propagation();
                if let Some(key) = TaskKey::of(&task) {
                    this.selected = Some(key.clone());
                    this.apply(&key, TaskChange::Toggle, window, cx);
                }
            })
        };
        let open = {
            let task = task.clone();
            cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
                this.open_task(&task, window, cx);
            })
        };
        // As das outras features vêm primeiro.
        let extra: Vec<AnyElement> = actions
            .into_iter()
            .map(|(action, look)| Self::action_button(index, task, action, look, cx))
            .collect();
        // As ações aparecem na linha em curso, na escolhida ou sob o ponteiro.
        let actions = h_flex()
            .w(zoomed(cx, TASK_ACTIONS_COLUMN))
            .flex_none()
            .justify_end()
            .gap(px(2.))
            .when(!selected && !running, |actions| {
                actions
                    .invisible()
                    .group_hover(ROW_GROUP, |style| style.visible())
            })
            .children(extra)
            .child(
                Self::row_button(
                    ("dates", index),
                    IconName::CalendarCog,
                    task,
                    Self::edit_dates,
                    cx,
                )
                .tooltip(t("tasks.dates.title")),
            )
            .child(
                Self::row_button(("rename", index), IconName::Pencil, task, Self::rename, cx)
                    .tooltip(t("tasks.rename")),
            );
        // O total gravado em cinza; na linha em curso, também a sessão em
        // laranja. Sem quem conte o tempo, a coluna sai.
        let time = extend::task_time(task, cx).map(|(total, session)| {
            h_flex()
                .debug_selector(move || format!("task-time-{index}"))
                .w(zoomed(cx, TASK_TIME_COLUMN))
                .flex_none()
                .justify_end()
                .items_baseline()
                .gap(zoomed(cx, SPACE_2))
                .text_color(muted)
                .map(|cell| {
                    if running {
                        cell.when(total > 0, |cell| {
                            let total = short_duration(total);
                            cell.child(
                                div()
                                    .text_size(zoomed(cx, TEXT_CAPTION))
                                    .child(tf("time.total", &[("duration", &total)])),
                            )
                        })
                        .child(
                            div()
                                .text_size(zoomed(cx, TEXT_BODY))
                                .font_semibold()
                                .text_color(cx.theme().link)
                                .child(clock(session)),
                        )
                    } else {
                        cell.text_size(zoomed(cx, TEXT_SMALL))
                            .when(total > 0, |cell| cell.child(short_duration(total)))
                    }
                })
        });
        let indent = depth.min(3) as f32 * TASK_INDENT;
        let row = h_flex()
            .id(("task", index))
            .group(ROW_GROUP)
            .debug_selector(move || format!("task-{index}"))
            .h(zoomed(cx, ROW_HEIGHT))
            .w_full()
            .pl(zoomed(cx, SPACE_3 + indent))
            .pr(zoomed(cx, SPACE_2))
            .gap(zoomed(cx, SPACE_2P5))
            .rounded(px(RADIUS_MD))
            .when(selected, |row| {
                row.bg(cx.theme().accent)
                    .border_1()
                    .border_color(cx.theme().input)
            })
            // A linha em curso, como no canvas do cronômetro.
            .when(running, |row| {
                row.bg(ring.opacity(0.16))
                    .border_1()
                    .border_color(ring.opacity(0.45))
            })
            .hover(|style| style.bg(cx.theme().accent.opacity(0.5)))
            .cursor_pointer()
            .on_click(open)
            .child(
                Checkbox::new(("done", index))
                    .checked(task.status == Status::Done)
                    .on_click(toggle),
            )
            .when_some(task.fields.priority, |row, priority| {
                let (icon, color) = match priority {
                    Priority::Highest => (IconName::ChevronsUp, cx.theme().danger),
                    Priority::High => (IconName::ChevronUp, cx.theme().warning),
                    Priority::Medium => (IconName::Equal, cx.theme().warning),
                    Priority::Low => (IconName::ChevronDown, muted),
                    Priority::Lowest => (IconName::ChevronsDown, muted),
                };
                row.child(Icon::new(icon).size(zoomed(cx, 15.)).text_color(color))
            })
            .child(match rename {
                Some(input) => div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&input).small())
                    .into_any_element(),
                None => div()
                    .min_w_0()
                    .truncate()
                    .text_size(zoomed(cx, TEXT_LARGE))
                    .when(running, |text| text.font_semibold())
                    .when(done, |text| text.line_through().text_color(muted))
                    .child(description)
                    .into_any_element(),
            })
            .children(tags.into_iter().map(|tag| {
                div()
                    .flex_none()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(muted)
                    .child(tag.to_owned())
            }))
            .when_some(task.fields.repeat.clone(), |row, rule| {
                row.child(
                    h_flex()
                        .flex_none()
                        .gap(zoomed(cx, SPACE_1))
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(muted)
                        .child(Icon::new(IconName::Repeat).size(zoomed(cx, 13.)))
                        .child(labels::repeat_label(scriba_shell::i18n::language(), &rule)),
                )
            })
            .when(blocked, |row| {
                row.child(
                    h_flex()
                        .flex_none()
                        .h(zoomed(cx, CHIP_HEIGHT))
                        .px(zoomed(cx, SPACE_2))
                        .gap(px(5.))
                        .rounded(px(RADIUS_SM))
                        .bg(cx.theme().popover)
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(secondary)
                        .child(Icon::new(IconName::Lock).size(zoomed(cx, 13.)))
                        .child(t("tasks.blocked")),
                )
            })
            .child(div().flex_1())
            .child(
                div()
                    .w(zoomed(cx, NOTE_COLUMN))
                    .flex_none()
                    .truncate()
                    .text_right()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(muted)
                    .child(note_path(task)),
            )
            .child(
                div()
                    .w(zoomed(cx, DUE_COLUMN))
                    .flex_none()
                    .text_right()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(due_color)
                    .children(due),
            )
            .children(time)
            .child(actions);
        // 1 px entre as linhas, como no canvas.
        div().pb(px(1.)).child(row).into_any_element()
    }

    /// Um botão da linha, que age sobre a tarefa dela sem abri-la.
    fn row_button(
        id: (&'static str, usize),
        icon: IconName,
        task: &Task,
        act: impl Fn(&mut Self, &Task, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Button {
        let task = task.clone();
        let selected_bg = scriba_shell::theme::selected(cx);
        let plain = ButtonCustomVariant::new(cx)
            .foreground(cx.theme().secondary_foreground)
            .hover(selected_bg)
            .hover_foreground(cx.theme().foreground)
            .active(selected_bg);
        Button::new(id)
            .custom(plain)
            .size(zoomed(cx, ROW_BUTTON))
            .px_0()
            .child(Icon::new(icon).size(zoomed(cx, 13.)))
            // Embaixo, como no desenho: em cima cobre a linha anterior.
            .tooltip_placement(Placement::Bottom)
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                act(this, &task, window, cx);
            }))
    }

    /// O botão de uma ação de outra feature; em curso, numa caixa laranja.
    fn action_button(
        index: usize,
        task: &Task,
        action: TaskAction,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let act =
            move |this: &mut Self, task: &Task, window: &mut Window, cx: &mut Context<Self>| {
                this.run_action(action, task, None, window, cx);
            };
        let mut button = Self::row_button((action.id, index), look.icon, task, act, cx);
        if look.running {
            let ring = cx.theme().ring;
            // A cor de base pinta o fundo a 20%: 0,8 dá os 16% do canvas.
            let orange = ButtonCustomVariant::new(cx)
                .color(ring.opacity(0.8))
                .foreground(cx.theme().link)
                .hover(ring.opacity(0.24))
                .active(ring.opacity(0.24));
            button = button.custom(orange);
        }
        let Some((shown, _)) = action.key.map(|key| key.hint) else {
            return button.tooltip(t(look.tooltip)).into_any_element();
        };
        // A dica com a tecla em caixa, como no desenho e no rodapé da lista.
        let tip = t(look.tooltip);
        div()
            .id((action.id, index))
            .debug_selector(move || format!("task-action-{}-{index}", action.id))
            .tooltip(move |window, cx| key_tip(tip.clone(), shown, window, cx))
            .child(button)
            .into_any_element()
    }
}

/// Uma dica com o texto e a tecla em caixa, no tom das dicas do desenho.
fn key_tip(
    text: SharedString,
    shown: &'static [&'static str],
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let theme = cx.theme();
    let (background, border) = (theme.accent, theme.input);
    Tooltip::element(move |_, cx| {
        h_flex()
            .gap(zoomed(cx, SPACE_2))
            .child(text.clone())
            .child(keys(shown.iter().copied(), cx))
    })
    .h(zoomed(cx, TASK_TOOLTIP_HEIGHT))
    .pl(zoomed(cx, SPACE_2P5))
    .pr(zoomed(cx, SPACE_1P5))
    .bg(background)
    .border_color(border)
    .text_size(zoomed(cx, TEXT_SMALL))
    .build(window, cx)
}
