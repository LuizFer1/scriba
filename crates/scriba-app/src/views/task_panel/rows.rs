//! Linhas da lista de tarefas.

use super::*;
use crate::app::zoomed;
use crate::keycaps::keycaps;
use crate::theme::metrics::{
    CHIP_HEIGHT, RADIUS_MD, RADIUS_SM, ROW_BUTTON, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3,
    TASK_GROUP_HEIGHT, TASK_GROUP_TOP, TASK_INDENT, TEXT_CAPTION, TEXT_LARGE, TEXT_SMALL,
    TIMER_COLUMN,
};
use gpui_kit::component::StyledExt as _;

/// O grupo de hover de uma linha, que mostra as ações dela.
const ROW_GROUP: &str = "task-row";
use crate::workspace::{PreviewAt, command_action, empty_state, shortcut, with_preview};

/// A tag da linha vai à parte, em cinza; a descrição fica sem ela.
fn split_tags(task: &Task) -> (String, Vec<&str>) {
    let tagged = |word: &str| {
        word.strip_prefix('#')
            .is_some_and(|tag| task.tags.iter().any(|known| known == tag))
    };
    let words: Vec<&str> = task.description.split_whitespace().collect();
    let text = words.iter().filter(|word| !tagged(word)).copied();
    let tags = words.iter().filter(|word| tagged(word)).copied().collect();
    (text.collect::<Vec<_>>().join(" "), tags)
}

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
            Row::Task { task, blocked } => self.render_task(index, task, *blocked, cx),
        }
    }

    pub(super) fn render_task(
        &self,
        index: usize,
        task: &Task,
        blocked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let secondary = cx.theme().secondary_foreground;
        let selected = self
            .selected
            .as_ref()
            .is_some_and(|key| same_place(key, task));
        let done = !task.status.is_open();
        let tracker = self.services.tracker.read(cx);
        let tracking =
            task.fields.id.is_some() && task.fields.id.as_deref() == tracker.running_task();
        let total = task.fields.id.as_deref().map_or(0, |id| tracker.total(id));
        let session = if tracking {
            tracker.elapsed(&host::now(cx))
        } else {
            0
        };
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
        let lang = crate::i18n::language();
        let due = task
            .fields
            .due
            .or(task.fields.scheduled)
            .map(|date| labels::due_label(lang, date, self.today));
        let (description, tags) = split_tags(task);
        // Os botões agem sobre a tarefa desta linha, sem abri-la.
        let button = |name: &'static str,
                      icon: IconName,
                      tooltip: &str,
                      act: fn(&mut Self, &Task, &mut Window, &mut Context<Self>),
                      cx: &mut Context<Self>| {
            let task = task.clone();
            Button::new((name, index))
                .ghost()
                .size(zoomed(cx, ROW_BUTTON))
                .icon(Icon::new(icon).size(zoomed(cx, 13.)))
                .tooltip(t(tooltip))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    act(this, &task, window, cx);
                }))
        };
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
        // As outras ações aparecem na linha escolhida ou sob o ponteiro.
        let extras = h_flex()
            .gap(px(2.))
            .when(!selected, |extras| {
                extras
                    .invisible()
                    .group_hover(ROW_GROUP, |style| style.visible())
            })
            .child(button(
                "focus",
                IconName::Clock,
                "pomodoro.link",
                Self::focus_on,
                cx,
            ))
            .child(button(
                "dates",
                IconName::CalendarCog,
                "tasks.dates.title",
                Self::edit_dates,
                cx,
            ))
            .child(button(
                "rename",
                IconName::Pencil,
                "tasks.rename",
                Self::rename,
                cx,
            ));
        let timer = h_flex()
            .w(zoomed(cx, TIMER_COLUMN))
            .flex_none()
            .gap(zoomed(cx, SPACE_1P5))
            .justify_end()
            .text_size(zoomed(cx, TEXT_SMALL))
            .map(|cell| {
                if tracking {
                    let running = cx.theme().link;
                    cell.text_color(running)
                        .font_semibold()
                        .child(clock(session))
                        .child(
                            button(
                                "stop",
                                IconName::Square,
                                "time.stop",
                                Self::toggle_tracking,
                                cx,
                            )
                            .text_color(running),
                        )
                } else {
                    cell.child(extras).child(
                        button(
                            "play",
                            IconName::Play,
                            "time.start",
                            Self::toggle_tracking,
                            cx,
                        )
                        .text_color(cx.theme().input),
                    )
                }
            });
        let indent = task.indent.min(3) as f32 * TASK_INDENT;
        let row = h_flex()
            .id(("task", index))
            .group(ROW_GROUP)
            .debug_selector(move || format!("task-{index}"))
            .h(zoomed(cx, ROW_HEIGHT))
            .w_full()
            .pl(zoomed(cx, SPACE_3 + indent))
            .pr(zoomed(cx, SPACE_3))
            .gap(zoomed(cx, SPACE_2P5))
            .rounded(px(RADIUS_MD))
            .when(selected, |row| {
                row.bg(cx.theme().accent)
                    .border_1()
                    .border_color(cx.theme().input)
            })
            .when(tracking && !selected, |row| {
                row.bg(cx.theme().primary.opacity(0.08))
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
                        .child(rule),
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
            .when(total > 0 && !tracking, |row| {
                row.child(
                    div()
                        .flex_none()
                        .text_size(zoomed(cx, TEXT_CAPTION))
                        .text_color(muted)
                        .child(short_duration(total)),
                )
            })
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
            .child(timer);
        let row = match TaskKey::of(task) {
            Some(key) => with_preview(
                row,
                self.workspace.clone(),
                key.path,
                PreviewAt::Line(key.line),
            ),
            None => row,
        };
        // 1 px entre as linhas, como no canvas.
        div().pb(px(1.)).child(row).into_any_element()
    }

    /// Estado vazio no início da coluna; sem tarefas de verdade, mostra a
    /// sintaxe e os comandos que levam a escrevê-las.
    pub(super) fn render_empty(&self, cx: &App) -> Div {
        let title = self.empty_text(cx);
        let fresh = self.vault.read(cx).fs.is_some()
            && self.services.scan.read(cx).is_ready()
            && !self.is_filtered(cx)
            && self.services.scan.read(cx).shown_tasks().next().is_none();
        let state = empty_state(
            IconName::ListChecks,
            title,
            if fresh {
                t("tasks.empty.syntax")
            } else {
                "".into()
            },
            None,
            cx,
        );
        if !fresh {
            return state;
        }
        let example = tf("tasks.empty.example", &[("date", &self.today.to_string())]);
        let button = |id, command, label| command_action(id, command, label, &self.workspace, cx);
        state
            .child(
                div()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().muted)
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(example),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .pt_1()
                    .child(
                        div()
                            .debug_selector(|| "tasks-empty-daily".to_owned())
                            .child(button("tasks-empty-daily", "note.daily", "cmd.daily")),
                    )
                    .child(
                        div()
                            .debug_selector(|| "tasks-empty-new".to_owned())
                            .child(button("tasks-empty-new", "note.new", "cmd.note_new")),
                    )
                    // Um atalho só, o da nota nova, no fim da linha.
                    .child(div().flex_1())
                    .children(shortcut("note.new", cx).map(|keys| keycaps(&keys, cx))),
            )
    }

    fn is_filtered(&self, cx: &App) -> bool {
        !self.text.read(cx).value().is_empty() || !self.tag.read(cx).value().is_empty()
    }

    pub(super) fn empty_text(&self, cx: &App) -> SharedString {
        if self.vault.read(cx).fs.is_none() {
            return t("tasks.empty.no_vault");
        }
        if !self.services.scan.read(cx).is_ready() {
            return t("tasks.loading");
        }
        t(match self.filter {
            _ if self.is_filtered(cx) => "tasks.empty.search",
            Filter::All => "tasks.empty.all",
            Filter::Today => "tasks.empty.today",
            Filter::Upcoming => "tasks.empty.upcoming",
            Filter::Overdue => "tasks.empty.overdue",
            Filter::NoDate => "tasks.empty.no_date",
            Filter::Done => "tasks.empty.done",
        })
    }
}
