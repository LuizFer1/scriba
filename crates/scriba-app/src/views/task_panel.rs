//! Painel de tarefas do vault (D36): filtros, busca, agrupamento, edição na
//! linha e das datas, e o cronômetro de cada tarefa.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::calendar::Date as PickerDate;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::date_picker::{DatePicker, DatePickerState};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::Date;
use scriba_core::tasks::{
    DateBucket, FieldEdit, Filter, GroupBy, GroupKey, Priority, Query, Recurrence, Status, Task,
    build_graph, group, select,
};

use super::edit::{self, TaskChange, TaskKey};
use super::{Services, clock, host, notice, short_duration, start_tracking, stop_tracking};
use crate::i18n::{t, tf};
use crate::workspace::Workspace;
use crate::workspace::panels::{PanelContext, VaultModel};

actions!(
    scriba_tasks,
    [
        SelectPrevious,
        SelectNext,
        ToggleDone,
        OpenTask,
        EditDescription,
        EditDates,
        ToggleTracking,
        Cancel,
        SaveDates
    ]
);

const LIST: &str = "TaskList";
const EDITING: &str = "TaskEditing";
const EDITOR: &str = "TaskDates";
const ROW_HEIGHT: f32 = 32.;

const FILTERS: [(Filter, &str); 6] = [
    (Filter::All, "tasks.filter.all"),
    (Filter::Today, "tasks.filter.today"),
    (Filter::Upcoming, "tasks.filter.upcoming"),
    (Filter::Overdue, "tasks.filter.overdue"),
    (Filter::NoDate, "tasks.filter.no_date"),
    (Filter::Done, "tasks.filter.done"),
];

const GROUPS: [(GroupBy, &str); 3] = [
    (GroupBy::Note, "tasks.group.note"),
    (GroupBy::Date, "tasks.group.date"),
    (GroupBy::Priority, "tasks.group.priority"),
];

const PRIORITIES: [(Option<Priority>, &str); 6] = [
    (None, "tasks.priority.none"),
    (Some(Priority::Lowest), "tasks.priority.lowest"),
    (Some(Priority::Low), "tasks.priority.low"),
    (Some(Priority::Medium), "tasks.priority.medium"),
    (Some(Priority::High), "tasks.priority.high"),
    (Some(Priority::Highest), "tasks.priority.highest"),
];

pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, Some(LIST)),
        KeyBinding::new("down", SelectNext, Some(LIST)),
        KeyBinding::new("space", ToggleDone, Some(LIST)),
        KeyBinding::new("enter", OpenTask, Some(LIST)),
        KeyBinding::new("e", EditDescription, Some(LIST)),
        KeyBinding::new("f2", EditDescription, Some(LIST)),
        KeyBinding::new("d", EditDates, Some(LIST)),
        KeyBinding::new("s", ToggleTracking, Some(LIST)),
        // O foco continua na lista quando o editor de datas abre.
        KeyBinding::new("escape", Cancel, Some(LIST)),
        KeyBinding::new("ctrl-enter", SaveDates, Some(LIST)),
        KeyBinding::new("escape", Cancel, Some(EDITING)),
        KeyBinding::new("escape", Cancel, Some(EDITOR)),
        KeyBinding::new("ctrl-enter", SaveDates, Some(EDITOR)),
    ]);
}

#[derive(Clone)]
enum Row {
    Header(SharedString, usize),
    Task { task: Box<Task>, blocked: bool },
}

struct DateEditor {
    key: TaskKey,
    task: Box<Task>,
    due: Entity<DatePickerState>,
    scheduled: Entity<DatePickerState>,
    start: Entity<DatePickerState>,
    priority: Option<Priority>,
    repeat: Entity<InputState>,
    /// A regra digitada não é entendida.
    invalid_rule: bool,
    _subscription: Subscription,
}

struct Rename {
    key: TaskKey,
    input: Entity<InputState>,
    _subscription: Subscription,
}

pub struct TaskPanel {
    workspace: WeakEntity<Workspace>,
    vault: Entity<VaultModel>,
    services: Services,
    focus: FocusHandle,
    filter: Filter,
    group_by: GroupBy,
    text: Entity<InputState>,
    tag: Entity<InputState>,
    rows: Vec<Row>,
    counts: [usize; 6],
    selected: Option<TaskKey>,
    renaming: Option<Rename>,
    dates: Option<DateEditor>,
    /// O dia usado nas linhas atuais.
    today: Date,
    scroll: UniformListScrollHandle,
    _subscriptions: Vec<Subscription>,
}

fn group_title(key: &GroupKey) -> SharedString {
    match key {
        GroupKey::Note(path) => path
            .to_string_lossy()
            .trim_end_matches(".md")
            .to_owned()
            .into(),
        GroupKey::Date(bucket) => t(match bucket {
            DateBucket::Overdue => "tasks.filter.overdue",
            DateBucket::Today => "tasks.filter.today",
            DateBucket::Upcoming => "tasks.filter.upcoming",
            DateBucket::NoDate => "tasks.filter.no_date",
            DateBucket::Done => "tasks.filter.done",
            DateBucket::Cancelled => "tasks.cancelled",
        }),
        GroupKey::Priority(priority) => t(PRIORITIES
            .iter()
            .find(|(known, _)| known == priority)
            .map_or("tasks.priority.none", |(_, key)| key)),
    }
}

fn picked(state: &Entity<DatePickerState>, cx: &App) -> Option<Date> {
    match state.read(cx).date() {
        PickerDate::Single(date) | PickerDate::Range(date, _) => date.map(host::from_picker),
    }
}

fn same_place(a: &TaskKey, task: &Task) -> bool {
    a.line == task.line && task.path.to_str() == Some(a.path.as_str())
}

impl TaskPanel {
    pub fn new(context: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let services = cx.global::<Services>().clone();
        let text =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("tasks.search.placeholder")));
        let tag = cx.new(|cx| InputState::new(window, cx).placeholder(t("tasks.tag.placeholder")));
        let on_input = |this: &mut Self,
                        _: &Entity<InputState>,
                        event: &InputEvent,
                        _: &mut Window,
                        cx: &mut Context<Self>| {
            if matches!(event, InputEvent::Change) {
                this.rebuild(cx);
            }
        };
        let subscriptions = vec![
            cx.subscribe_in(&text, window, on_input),
            cx.subscribe_in(&tag, window, on_input),
            cx.observe(&services.scan, |this, _, cx| this.rebuild(cx)),
            cx.observe(&services.tracker, |_, _, cx| cx.notify()),
            cx.observe(&services.timers, |_, _, cx| cx.notify()),
            cx.observe(&context.vault, |_, _, cx| cx.notify()),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut panel = Self {
            workspace: context.workspace.clone(),
            vault: context.vault.clone(),
            services,
            focus,
            filter: Filter::All,
            group_by: GroupBy::Date,
            text,
            tag,
            rows: Vec::new(),
            counts: [0; 6],
            selected: None,
            renaming: None,
            dates: None,
            today: host::today(cx),
            scroll: UniformListScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        panel.rebuild(cx);
        panel
    }

    fn query(&self, filter: Filter, cx: &App) -> Query {
        Query {
            filter,
            text: self.text.read(cx).value().to_string(),
            tag: self.tag.read(cx).value().to_string(),
        }
    }

    /// Refaz as linhas e as contagens.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.today = host::today(cx);
        let tasks: Vec<Task> = self.services.scan.read(cx).tasks().cloned().collect();
        let blocked = build_graph(&tasks).blocked;
        let blocked: std::collections::HashSet<(std::path::PathBuf, usize)> = tasks
            .iter()
            .zip(blocked)
            .filter(|(_, blocked)| *blocked)
            .map(|(task, _)| (task.path.clone(), task.line))
            .collect();
        for (slot, (filter, _)) in self.counts.iter_mut().zip(FILTERS) {
            let query = Query {
                filter,
                text: self.text.read(cx).value().to_string(),
                tag: self.tag.read(cx).value().to_string(),
            };
            *slot = select(&tasks, &query, self.today).len();
        }
        let query = self.query(self.filter, cx);
        let selected = select(&tasks, &query, self.today);
        self.rows = group(&selected, self.group_by, self.today)
            .into_iter()
            .flat_map(|group| {
                let header = Row::Header(group_title(&group.key), group.tasks.len());
                let tasks = group.tasks.into_iter().map(|task| Row::Task {
                    blocked: blocked.contains(&(task.path.clone(), task.line)),
                    task: Box::new(task.clone()),
                });
                std::iter::once(header).chain(tasks).collect::<Vec<_>>()
            })
            .collect();
        // A seleção acompanha a linha, mesmo que o texto dela tenha mudado.
        self.selected = self.selected.take().and_then(|key| {
            self.rows.iter().find_map(|row| match row {
                Row::Task { task, .. } if same_place(&key, task) => TaskKey::of(task),
                _ => None,
            })
        });
        cx.notify();
    }

    pub fn filter(&self) -> Filter {
        self.filter
    }

    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.rebuild(cx);
    }

    pub fn set_group_by(&mut self, group_by: GroupBy, cx: &mut Context<Self>) {
        self.group_by = group_by;
        self.rebuild(cx);
    }

    /// Descrições listadas, na ordem em que aparecem.
    pub fn visible(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter_map(|row| match row {
                Row::Task { task, .. } => Some(task.description.clone()),
                Row::Header(..) => None,
            })
            .collect()
    }

    /// Contagens na ordem: todas, hoje, próximas, vencidas, sem data, feitas.
    pub fn counts(&self) -> [usize; 6] {
        self.counts
    }

    pub fn filter_fields(&self) -> [Entity<InputState>; 2] {
        [self.text.clone(), self.tag.clone()]
    }

    pub fn is_editing_dates(&self) -> bool {
        self.dates.is_some()
    }

    fn tasks(&self) -> impl Iterator<Item = (usize, &Task)> {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| match row {
                Row::Task { task, .. } => Some((index, task.as_ref())),
                Row::Header(..) => None,
            })
    }

    fn selected_task(&self) -> Option<Task> {
        let key = self.selected.as_ref()?;
        self.tasks()
            .find(|(_, task)| same_place(key, task))
            .map(|(_, task)| task.clone())
    }

    fn move_selection(&mut self, forward: bool, cx: &mut Context<Self>) {
        let tasks: Vec<(usize, &Task)> = self.tasks().collect();
        if tasks.is_empty() {
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|key| tasks.iter().position(|(_, task)| same_place(key, task)));
        let next = match current {
            None => 0,
            Some(at) if forward => (at + 1).min(tasks.len() - 1),
            Some(at) => at.saturating_sub(1),
        };
        let (row, task) = tasks[next];
        let key = TaskKey::of(task);
        self.selected = key;
        self.scroll.scroll_to_item(row, ScrollStrategy::Top);
        cx.notify();
    }

    /// Aplica uma mudança pela janela principal.
    fn apply(
        &mut self,
        key: &TaskKey,
        change: TaskChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let result = self.workspace.update(cx, |workspace, cx| {
            edit::edit_task(workspace, key, &change, window, cx)
        });
        match result {
            Ok(Ok(applied)) => {
                if applied.unsupported_rule.is_some() {
                    notice(window, cx, "tasks.notice.rule");
                }
                if applied.delete_requested {
                    notice(window, cx, "tasks.notice.kept");
                }
                true
            }
            Ok(Err(error)) => {
                notice(window, cx, error.key());
                self.rebuild(cx);
                false
            }
            Err(_) => false,
        }
    }

    fn open_task(&mut self, task: &Task, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        self.selected = Some(key.clone());
        let found = (!task.description.is_empty()).then(|| task.description.clone());
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.open_line(&key.path, key.line, found.as_deref(), window, cx);
            })
            .ok();
    }

    fn rename(&mut self, task: &Task, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        let input = cx.new(|cx| InputState::new(window, cx));
        let description = task.description.clone();
        input.update(cx, |input, cx| {
            input.set_value(description, window, cx);
            input.focus(window, cx);
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.finish_rename(true, window, cx);
            }
        });
        self.selected = Some(key.clone());
        self.renaming = Some(Rename {
            key,
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn finish_rename(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.renaming.take() else {
            return;
        };
        if save {
            let text = rename.input.read(cx).value().trim().to_owned();
            let unchanged = self
                .tasks()
                .any(|(_, task)| same_place(&rename.key, task) && task.description == text);
            if !unchanged && !text.is_empty() {
                self.apply(&rename.key, TaskChange::Description(text), window, cx);
            }
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn edit_dates(&mut self, task: &Task, window: &mut Window, cx: &mut Context<Self>) {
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

    fn close_dates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dates = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Grava só os campos que mudaram.
    fn save_dates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Abre o diálogo de alarme avulso com o título e o dia da tarefa.
    fn remind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.dates else {
            return;
        };
        let date = picked(&editor.due, cx).or_else(|| picked(&editor.scheduled, cx));
        let title = editor.task.description.clone();
        super::timers_panel::new_alarm_dialog(title, date, window, cx);
    }

    fn toggle_tracking(&mut self, task: &Task, window: &mut Window, cx: &mut Context<Self>) {
        let running = self
            .services
            .tracker
            .read(cx)
            .running_task()
            .map(str::to_owned);
        if running.is_some() && task.fields.id == running {
            return stop_tracking(window, cx);
        }
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        self.selected = Some(key.clone());
        self.workspace
            .update(cx, |workspace, cx| {
                start_tracking(workspace, &key, window, cx)
            })
            .ok();
    }

    fn focus_on(&mut self, task: &Task, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        let result = self.workspace.update(cx, |workspace, cx| {
            edit::ensure_id(workspace, &key, window, cx)
        });
        match result {
            Ok(Ok((id, key))) => {
                let note = Some(key.path.as_str().to_owned());
                let alert = self
                    .services
                    .timers
                    .update(cx, |timers, cx| timers.set_task(Some(id), note, cx));
                super::announce(alert.into_iter().collect(), cx);
                notice(window, cx, "pomodoro.linked_notice");
            }
            Ok(Err(error)) => notice(window, cx, error.key()),
            Err(_) => {}
        }
    }

    fn render_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        match &self.rows[index] {
            Row::Header(title, count) => h_flex()
                .h(px(ROW_HEIGHT))
                .w_full()
                .px_3()
                .gap_2()
                .items_end()
                .pb_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child(div().truncate().child(title.clone()))
                .child(div().child(count.to_string()))
                .into_any_element(),
            Row::Task { task, blocked } => self.render_task(index, task, *blocked, cx),
        }
    }

    fn render_task(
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
        let spent = task.fields.id.as_deref().map_or(0, |id| tracker.total(id))
            + if tracking {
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
        h_flex()
            .id(("task", index))
            .h(px(ROW_HEIGHT))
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
                        .items_center()
                        .text_xs()
                        .text_color(cx.theme().warning)
                        .child(Icon::new(IconName::Lock).xsmall())
                        .child(t("tasks.blocked")),
                )
            })
            .when(task.fields.repeat.is_some(), |row| {
                row.child(Icon::new(IconName::Repeat).xsmall().text_color(muted))
            })
            .when_some(task.fields.due, |row, due| {
                row.child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .text_xs()
                        .text_color(due_color)
                        .child(Icon::new(IconName::Calendar).xsmall())
                        .child(date(due)),
                )
            })
            .when(task.fields.due.is_none(), |row| {
                row.when_some(task.fields.scheduled, |row, scheduled| {
                    row.child(div().text_xs().text_color(muted).child(date(scheduled)))
                })
            })
            .child(
                div()
                    .max_w(px(140.))
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(note),
            )
            .child(
                div()
                    .w(px(56.))
                    .flex_shrink_0()
                    .text_right()
                    .text_xs()
                    .text_color(if tracking { cx.theme().primary } else { muted })
                    .when(tracking, |text| text.child(clock(spent)))
                    .when(!tracking && spent > 0, |text| {
                        text.child(short_duration(spent))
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
            ))
            .into_any_element()
    }

    fn render_dates(&self, editor: &DateEditor, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let field = |label: &str, state: &Entity<DatePickerState>| {
            v_flex()
                .gap_1()
                .child(div().text_xs().text_color(muted).child(t(label)))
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
                    .child(SharedString::from(editor.task.description.clone())),
            )
            .child(field("tasks.dates.due", &editor.due))
            .child(field("tasks.dates.scheduled", &editor.scheduled))
            .child(field("tasks.dates.start", &editor.start))
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_xs().text_color(muted).child(t("tasks.priority")))
                    .child(h_flex().flex_wrap().gap_1().children(priorities)),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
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
                                .text_xs()
                                .text_color(cx.theme().danger)
                                .child(t("tasks.dates.repeat.invalid")),
                        )
                    }),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("dates-remind")
                            .small()
                            .ghost()
                            .icon(IconName::Bell)
                            .tooltip(t("alarm.remind"))
                            .on_click(cx.listener(|this, _, window, cx| this.remind(window, cx))),
                    )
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

    fn empty_text(&self, cx: &App) -> SharedString {
        if self.vault.read(cx).fs.is_none() {
            return t("tasks.empty.no_vault");
        }
        if !self.services.scan.read(cx).is_ready() {
            return t("tasks.loading");
        }
        let filtered =
            !self.text.read(cx).value().is_empty() || !self.tag.read(cx).value().is_empty();
        t(match self.filter {
            _ if filtered => "tasks.empty.search",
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

impl Focusable for TaskPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TaskPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.today != host::today(cx) {
            self.rebuild(cx);
        }
        let filters = FILTERS
            .iter()
            .zip(self.counts)
            .enumerate()
            .map(|(index, ((filter, key), count))| {
                let filter = *filter;
                Button::new(("filter", index))
                    .xsmall()
                    .ghost()
                    .label(tf(
                        "tasks.filter.count",
                        &[("name", &t(key)), ("count", &count.to_string())],
                    ))
                    .selected(self.filter == filter)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)))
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
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child(self.empty_text(cx))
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
                            .text_xs()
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
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(t("tasks.keys")),
            )
    }
}
