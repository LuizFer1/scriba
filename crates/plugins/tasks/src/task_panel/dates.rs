//! Editor das datas de uma tarefa.

use super::extend::Place;
use super::*;

impl TaskPanel {
    pub(super) fn edit_dates(&mut self, task: &Task, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        let mut picker = |date: Option<Date>, cx: &mut Context<Self>| {
            let state = cx.new(|cx| DatePickerState::new(window, cx).date_format("%Y-%m-%d"));
            if date.is_some() {
                state.update(cx, |state, cx| {
                    state.set_date(PickerDate::Single(date.map(host::to_picker)), window, cx)
                });
            }
            state
        };
        let due = picker(task.fields.due, cx);
        let scheduled = picker(task.fields.scheduled, cx);
        let start = picker(task.fields.start, cx);
        let repeat = cx
            .new(|cx| InputState::new(window, cx).placeholder(t("tasks.dates.repeat.placeholder")));
        let rule = task.fields.repeat.clone().unwrap_or_default();
        repeat.update(cx, |input, cx| input.set_value(rule, window, cx));
        let subscription = cx.subscribe_in(&repeat, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.save_dates(window, cx);
            }
        });
        self.selected = Some(key.clone());
        self.dates = Some(DateEditor {
            key,
            task: Box::new(task.clone()),
            due,
            scheduled,
            start,
            priority: task.fields.priority,
            repeat,
            invalid_rule: false,
            _subscription: subscription,
        });
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn close_dates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dates = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Grava só os campos que mudaram.
    pub(super) fn save_dates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.dates else {
            return;
        };
        let rule = editor.repeat.read(cx).value().trim().to_owned();
        let rule = (!rule.is_empty()).then_some(rule);
        let before = &editor.task.fields;
        if rule != before.repeat
            && rule
                .as_deref()
                .is_some_and(|rule| Recurrence::parse(rule).is_none())
        {
            editor.invalid_rule = true;
            cx.notify();
            return;
        }
        let mut edits = Vec::new();
        let due = picked(&editor.due, cx);
        if due != before.due {
            edits.push(FieldEdit::Due(due));
        }
        let scheduled = picked(&editor.scheduled, cx);
        if scheduled != before.scheduled {
            edits.push(FieldEdit::Scheduled(scheduled));
        }
        let start = picked(&editor.start, cx);
        if start != before.start {
            edits.push(FieldEdit::Start(start));
        }
        if editor.priority != before.priority {
            edits.push(FieldEdit::Priority(editor.priority));
        }
        if rule != before.repeat {
            edits.push(FieldEdit::Repeat(rule));
        }
        let key = editor.key.clone();
        if edits.is_empty() || self.apply(&key, TaskChange::Fields(edits), window, cx) {
            self.close_dates(window, cx);
        }
    }

    pub(super) fn render_dates(
        &self,
        editor: &DateEditor,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let field = |label: &str, state: &Entity<DatePickerState>| {
            v_flex()
                .gap_1()
                .child(div().text_caption().text_color(muted).child(t(label)))
                .child(DatePicker::new(state).small().cleanable(true))
        };
        let priorities = PRIORITIES
            .iter()
            .enumerate()
            .map(|(index, (priority, key))| {
                let priority = *priority;
                let button = Button::new(("priority", index))
                    .xsmall()
                    .outline()
                    .label(t(key))
                    .selected(editor.priority == priority)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.dates {
                            editor.priority = priority;
                            cx.notify();
                        }
                    }));
                // `debug_selector` serve aos testes.
                div()
                    .debug_selector(move || format!("task-priority-{index}"))
                    .child(button)
            })
            .collect::<Vec<_>>();
        let actions = extend::registered(cx)
            .into_iter()
            .filter(|action| action.place == Place::Dates)
            .map(|action| {
                let look = (action.look)(&editor.task, cx);
                Button::new(action.id)
                    .small()
                    .ghost()
                    .icon(look.icon)
                    .tooltip(t(look.tooltip))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let Some(editor) = &this.dates else {
                            return;
                        };
                        let date =
                            picked(&editor.due, cx).or_else(|| picked(&editor.scheduled, cx));
                        let task = editor.task.clone();
                        this.run_action(action, &task, date, window, cx);
                    }))
            })
            .collect::<Vec<_>>();
        v_flex()
            .key_context(EDITOR)
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.close_dates(window, cx)))
            .on_action(cx.listener(|this, _: &SaveDates, window, cx| this.save_dates(window, cx)))
            .w(px(272.))
            .h_full()
            .flex_shrink_0()
            .gap_3()
            .p_3()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .truncate()
                    .child(labels::split_tags(&editor.task.description, &editor.task.tags).0),
            )
            .child(field("tasks.dates.due", &editor.due))
            .child(field("tasks.dates.scheduled", &editor.scheduled))
            .child(field("tasks.dates.start", &editor.start))
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child(t("tasks.priority")),
                    )
                    .child(h_flex().flex_wrap().gap_1().children(priorities)),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child(t("tasks.dates.repeat")),
                    )
                    .child(
                        div()
                            .debug_selector(|| "task-repeat".to_owned())
                            .child(Input::new(&editor.repeat).small()),
                    )
                    .when(editor.invalid_rule, |field| {
                        field.child(
                            div()
                                .debug_selector(|| "task-repeat-error".to_owned())
                                .text_caption()
                                .text_color(cx.theme().danger)
                                .child(t("tasks.dates.repeat.invalid")),
                        )
                    }),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .children(actions)
                    .child(div().flex_1())
                    .child(
                        Button::new("dates-cancel")
                            .small()
                            .label(t("tasks.cancel"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_dates(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("dates-save")
                            .small()
                            .primary()
                            .label(t("tasks.save"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_dates(window, cx)),
                            ),
                    ),
            )
    }
}
