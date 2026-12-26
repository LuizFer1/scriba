//! Painel de tarefas do vault (D36): filtros, busca, agrupamento, edição na
//! linha e das datas, e o que outras features registram em [`extend`].

use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::TextCaption as _;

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
use scriba_features::tasks::{
    DateBucket, FieldEdit, Filter, GroupBy, GroupKey, Priority, Query, Recurrence, Status, Task,
    build_graph, group, select,
};

use crate::edit::{self, TaskChange, TaskKey};
use crate::task_facts;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command;
use scriba_shell::i18n::{t, tf};
use scriba_shell::ui::notice::notice;
use scriba_shell::ui::time::{clock, short_duration};
use scriba_shell::views::host;
use scriba_shell::views::vault_scan::{self, VaultScan};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::panels::{
    PanelContext, Placement, VaultModel, ViewSpec, register_view,
};

mod actions;
mod dates;
mod empty;
pub mod extend;
pub(crate) mod inline_fields;
pub mod labels;
mod render;
mod rows;

actions!(
    scriba_tasks,
    [
        SelectPrevious,
        SelectNext,
        ToggleDone,
        OpenTask,
        EditDescription,
        EditDates,
        Cancel,
        SaveDates
    ]
);

pub const TASKS_VIEW: &str = "tasks";

const LIST: &str = "TaskList";
const EDITING: &str = "TaskEditing";
const EDITOR: &str = "TaskDates";
use scriba_shell::theme::metrics::{DUE_COLUMN, NOTE_COLUMN, TASK_ROW_HEIGHT as ROW_HEIGHT};
use scriba_shell::views::header::{caption, filter_tab, header, pill, title_row};

const FILTERS: [(Filter, &str); 6] = [
    (Filter::Open, "tasks.filter.all"),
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

/// O leitor de tarefas, a vista, os campos no editor, os atalhos e a barra de
/// status.
pub(super) fn register(cx: &mut Registrar) {
    vault_scan::register_reader(cx, task_facts::reader());
    register_view(
        cx,
        ViewSpec {
            id: TASKS_VIEW,
            title_key: "tasks.title",
            icon: IconName::ListChecks,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| cx.new(|cx| TaskPanel::new(context, window, cx)).into(),
        },
    );
    scriba_shell::editor::register_inline_fields(cx, inline_fields::INLINE_FIELDS);
    bind_keys(cx);
    host::register_view_status(cx, TASKS_VIEW, open_tasks_status);
}

/// Na barra de status: as tarefas abertas, as mesmas do título da vista.
fn open_tasks_status(view: &AnyView, cx: &App) -> Option<AnyElement> {
    let panel = view.clone().downcast::<TaskPanel>().ok()?;
    let open = panel.read(cx).counts()[0];
    let key = if open == 1 {
        "status.open_task"
    } else {
        "status.open_tasks"
    };
    Some(
        div()
            .debug_selector(move || format!("status-open-tasks-{open}"))
            .child(tf(key, &[("count", &open.to_string())]))
            .into_any_element(),
    )
}

pub(super) fn register_commands(cx: &mut Registrar) {
    register_command(
        cx,
        Command {
            id: "tasks.open",
            title_key: "tasks.cmd.open",
            default_keys: &["ctrl-shift-t"],
            run: |workspace, window, cx| workspace.open_view(TASKS_VIEW, window, cx),
        },
    );
}

fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, Some(LIST)),
        KeyBinding::new("down", SelectNext, Some(LIST)),
        KeyBinding::new("space", ToggleDone, Some(LIST)),
        KeyBinding::new("enter", OpenTask, Some(LIST)),
        KeyBinding::new("e", EditDescription, Some(LIST)),
        KeyBinding::new("f2", EditDescription, Some(LIST)),
        KeyBinding::new("d", EditDates, Some(LIST)),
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
    /// Título, contagem e se é o grupo das atrasadas, em vermelho.
    Header(SharedString, usize, bool),
    /// `depth`: quantas tarefas mães dela estão no mesmo grupo, logo acima.
    Task {
        task: Box<Task>,
        blocked: bool,
        depth: usize,
    },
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
    scan: Entity<VaultScan>,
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
    /// As linhas têm alturas diferentes: títulos de grupo e tarefas.
    list: ListState,
    _subscriptions: Vec<Subscription>,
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
        let scan = vault_scan::shared(cx);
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
        let mut subscriptions = vec![
            cx.subscribe_in(&text, window, on_input),
            cx.subscribe_in(&tag, window, on_input),
            cx.observe(&scan, |this, _, cx| this.rebuild(cx)),
            cx.observe(&context.vault, |_, _, cx| cx.notify()),
        ];
        subscriptions.extend(extend::watches(cx).into_iter().map(|watch| watch(cx)));
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut panel = Self {
            workspace: context.workspace.clone(),
            vault: context.vault.clone(),
            scan,
            focus,
            filter: Filter::Open,
            group_by: GroupBy::Date,
            text,
            tag,
            rows: Vec::new(),
            counts: [0; 6],
            selected: None,
            renaming: None,
            dates: None,
            today: host::today(cx),
            list: ListState::new(0, ListAlignment::Top, px(400.)),
            _subscriptions: subscriptions,
        };
        panel.rebuild(cx);
        panel
    }

    /// A busca e a tag, em todas as abas.
    fn query(&self, cx: &App) -> Query {
        Query {
            filter: Filter::All,
            text: self.text.read(cx).value().to_string(),
            tag: self.tag.read(cx).value().to_string(),
        }
    }

    /// Refaz as linhas e as contagens.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.today = host::today(cx);
        let scan = self.scan.read(cx);
        let all: Vec<Task> = task_facts::tasks(scan).cloned().collect();
        // Bloqueio vem de todas as tarefas; só as exibidas entram no painel.
        let blocks = build_graph(&all).blocked;
        let tasks: Vec<Task> = task_facts::shown_tasks(scan).cloned().collect();
        let blocked: std::collections::HashSet<(std::path::PathBuf, usize)> = all
            .iter()
            .zip(blocks)
            .filter(|(_, blocked)| *blocked)
            .map(|(task, _)| (task.path.clone(), task.line))
            .collect();
        // A parte de cada tarefa segue a da mãe, como na lista.
        let matching = select(&tasks, &self.query(cx), self.today);
        let buckets = labels::buckets(&matching, self.today);
        let accepted = |filter: Filter, task: &Task| {
            filter.accepts(buckets[&(task.path.as_path(), task.line)])
        };
        for (slot, (filter, _)) in self.counts.iter_mut().zip(FILTERS) {
            *slot = matching
                .iter()
                .filter(|task| accepted(filter, task))
                .count();
        }
        let selected: Vec<&Task> = matching
            .iter()
            .copied()
            .filter(|task| accepted(self.filter, task))
            .collect();
        let blocked = &blocked;
        let lang = scriba_shell::i18n::language();
        let mut parts: Vec<(SharedString, Vec<&Task>, bool)> =
            group(&selected, self.group_by, self.today)
                .into_iter()
                .flat_map(|group| {
                    let overdue = group.key == GroupKey::Date(DateBucket::Overdue);
                    let parts = match group.key {
                        GroupKey::Date(DateBucket::Upcoming) => {
                            labels::upcoming_parts(lang, self.today, group.tasks)
                        }
                        GroupKey::Date(DateBucket::Today) => {
                            vec![(labels::today_title(lang, self.today), group.tasks)]
                        }
                        ref key => vec![(labels::group_title(key), group.tasks)],
                    };
                    parts
                        .into_iter()
                        .map(move |(title, tasks)| (title, tasks, overdue))
                })
                .collect();
        labels::adopt(&mut parts, self.today);
        self.rows = parts
            .into_iter()
            .filter(|(_, tasks, _)| !tasks.is_empty())
            .flat_map(|(title, tasks, overdue)| {
                let header = Row::Header(title, tasks.len(), overdue);
                // A subtarefa recua sob a mãe só quando a mãe está no grupo.
                let rows = labels::nest(&tasks)
                    .into_iter()
                    .map(|(task, depth)| Row::Task {
                        blocked: blocked.contains(&(task.path.clone(), task.line)),
                        task: Box::new(task.clone()),
                        depth,
                    });
                std::iter::once(header).chain(rows).collect::<Vec<_>>()
            })
            .collect();
        if self.list.item_count() == self.rows.len() {
            self.list.remeasure();
        } else {
            self.list.reset(self.rows.len());
        }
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

    /// Quantas tarefas listadas estão bloqueadas por outra ainda aberta.
    pub fn blocked_count(&self) -> usize {
        let blocked = |row: &&Row| matches!(row, Row::Task { blocked: true, .. });
        self.rows.iter().filter(blocked).count()
    }

    /// Contagem de cada filtro; zero não aparece.
    pub fn filter_badges(&self) -> [Option<usize>; 6] {
        self.counts.map(|count| (count > 0).then_some(count))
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
        self.list.scroll_to_reveal_item(row);
        cx.notify();
    }
}

impl Focusable for TaskPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
