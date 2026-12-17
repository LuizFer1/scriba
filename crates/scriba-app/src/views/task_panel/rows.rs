//! Linhas da lista de tarefas.

use super::*;
use crate::keycaps::keycaps;
use crate::workspace::{PreviewAt, command_action, empty_state, shortcut, with_preview};

impl TaskPanel {
    pub(super) fn render_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        match &self.rows[index] {
            Row::Header(title, count) => h_flex()
                .h(crate::app::zoomed(cx, ROW_HEIGHT))
                .w_full()
                .px_3()
                .gap_2()
                .items_end()
                .pb_1()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title.clone()),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(cx.theme().muted_foreground)
                        .child(count.to_string()),
                )
                .into_any_element(),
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
        let due_color = if overdue { cx.theme().danger } else { muted };
        let date = |date: Date| -> String {
            if date == self.today {
                t("tasks.filter.today").to_string()
            } else {
                date.to_string()
            }
        };
        let note = task
            .path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Os botões agem sobre a tarefa desta linha, sem abri-la.
        let button = |name: &'static str,
                      icon: IconName,
                      tooltip: &str,
                      act: fn(&mut Self, &Task, &mut Window, &mut Context<Self>),
                      cx: &mut Context<Self>| {
            let task = task.clone();
            Button::new((name, index))
                .xsmall()
                .ghost()
                .icon(icon)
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
        let row = h_flex()
            .id(("task", index))
            .debug_selector(move || format!("task-{index}"))
            .h(crate::app::zoomed(cx, ROW_HEIGHT))
            .w_full()
            .px_3()
            .pl(px(12.
                + if self.group_by == GroupBy::Note {
                    task.indent as f32 * 4.
                } else {
                    0.
                }))
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border.opacity(0.5))
            .when_selected(selected, cx.theme().accent)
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
                row.child(Icon::new(icon).xsmall().text_color(color))
            })
            .child(match rename {
                Some(input) => div().flex_1().min_w_0().child(Input::new(&input).xsmall()),
                None => div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(done, |text| text.line_through().text_color(muted))
                    .child(SharedString::from(task.description.clone())),
            })
            .when(blocked, |row| {
                row.child(
                    h_flex()
                        .gap_1()
                        .px_1p5()
                        .items_center()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().warning)
                        .text_caption()
                        .text_color(cx.theme().warning)
                        .child(Icon::new(IconName::Lock).xsmall())
                        .child(t("tasks.blocked")),
                )
            })
            .when(task.fields.repeat.is_some(), |row| {
                row.child(Icon::new(IconName::Repeat).xsmall().text_color(muted))
            })
            .child(
                div()
                    .w(crate::app::zoomed(cx, NOTE_COLUMN))
                    .flex_shrink_0()
                    .truncate()
                    .text_caption()
                    .text_color(muted)
                    .child(note),
            )
            .child(
                h_flex()
                    .w(crate::app::zoomed(cx, DUE_COLUMN))
                    .flex_shrink_0()
                    .gap_1()
                    .items_center()
                    .text_caption()
                    .text_color(due_color)
                    .when_some(task.fields.due, |cell, due| {
                        cell.child(Icon::new(IconName::Calendar).xsmall())
                            .child(date(due))
                    })
                    .when(task.fields.due.is_none(), |cell| {
                        cell.when_some(task.fields.scheduled, |cell, scheduled| {
                            cell.child(date(scheduled))
                        })
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .gap_1()
                    .justify_end()
                    .text_caption()
                    .text_color(muted)
                    .when(tracking, |cell| {
                        cell.child(div().text_color(cx.theme().primary).child(clock(session)))
                    })
                    .when(total > 0, |cell| {
                        cell.when(tracking, |cell| cell.child("/"))
                            .child(short_duration(total))
                    }),
            )
            .child(if tracking {
                button(
                    "stop",
                    IconName::Square,
                    "time.stop",
                    Self::toggle_tracking,
                    cx,
                )
            } else {
                button(
                    "play",
                    IconName::Play,
                    "time.start",
                    Self::toggle_tracking,
                    cx,
                )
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
        match TaskKey::of(task) {
            Some(key) => with_preview(
                row,
                self.workspace.clone(),
                key.path,
                PreviewAt::Line(key.line),
            ),
            None => row,
        }
        .into_any_element()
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

/// Fundo da linha selecionada.
trait SelectedRow: Styled + Sized {
    fn when_selected(self, selected: bool, color: Hsla) -> Self {
        if selected { self.bg(color) } else { self }
    }
}

impl<T: Styled> SelectedRow for T {}
