//! Calendário (v0.5): mês, semana e dia, com eventos, alarmes e tarefas com
//! data. Arrastar cria, move e redimensiona; o teclado faz o mesmo.

use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::{HINTS_BAR_INSET, TextCaption as _};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::ToSpan as _;
use jiff::civil::{Date, Time, Weekday};
use scriba_core::dates::When;
use scriba_core::vault::VaultPath;
use scriba_features::tasks::Status;
use scriba_features::time::calendar::{
    DatedTask, EntryKind, WeekStart, day_entries, month_grid, week_days,
};
use scriba_features::time::events::Event;

use crate::calendar_model::{
    DAY_MINUTES, DEFAULT_LENGTH, columns, format_time, hour24, minute_of, move_event, resize_event,
    snap, time_at, week_start,
};
use crate::event_dialog::{Target, change_event, open_event_dialog};
use crate::event_facts;
use scriba_plugin_tasks::edit::{self, TaskChange, TaskKey};
use scriba_plugin_tasks::task_facts;
use scriba_plugin_tracking::tracking::{self, Tracker};
use scriba_shell::app::AppState;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command;
use scriba_shell::i18n::{t, tf};
use scriba_shell::ui::notice::notice;
use scriba_shell::views::host;
use scriba_shell::views::vault_scan::{self, VaultScan};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::panels::{PanelContext, Placement, ViewSpec, register_view};

mod chip;
mod day_panel;
mod header;
mod hours;
mod interaction;
mod month;

actions!(
    scriba_calendar,
    [
        PreviousDay,
        NextDay,
        PreviousWeek,
        NextWeek,
        PreviousPeriod,
        NextPeriod,
        GoToday,
        MonthMode,
        WeekMode,
        DayMode,
        NewEvent,
        NextEntry,
        PreviousEntry,
        EditEntry,
        ToggleEntry,
        OpenEntry,
        EarlierEvent,
        LaterEvent,
        EventDayBack,
        EventDayForward,
        ShorterEvent,
        LongerEvent,
        Dismiss
    ]
);

pub const CALENDAR_VIEW: &str = "calendar";

const CONTEXT: &str = "Calendar";
pub(crate) use scriba_shell::theme::metrics::HOUR_HEIGHT;
/// Itens mostrados numa célula do mês antes do "+n".
const MONTH_ITEMS: usize = 3;
/// A que hora a grade abre.
const FIRST_HOUR: f32 = 7.;

/// O leitor de eventos, a vista e os atalhos.
pub(super) fn register(cx: &mut Registrar) {
    vault_scan::register_reader(cx, event_facts::reader());
    register_view(
        cx,
        ViewSpec {
            id: CALENDAR_VIEW,
            title_key: "calendar.title",
            icon: IconName::CalendarDays,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| cx.new(|cx| CalendarView::new(context, window, cx)).into(),
        },
    );
    bind_keys(cx);
}

pub(super) fn register_commands(cx: &mut Registrar) {
    register_command(
        cx,
        Command {
            id: "calendar.open",
            title_key: "calendar.cmd.open",
            default_keys: &[],
            run: |workspace, window, cx| workspace.open_view(CALENDAR_VIEW, window, cx),
        },
    );
    register_command(
        cx,
        Command {
            id: "calendar.new",
            title_key: "calendar.cmd.new",
            default_keys: &[],
            run: |_, window, cx| {
                // O diálogo lê a janela, que agora está em atualização.
                window.defer(cx, |window, cx| {
                    let event = Event::new(When::Date(host::today(cx)));
                    open_event_dialog(Target::New(event), window, cx);
                });
            },
        },
    );
}

pub fn bind_keys(cx: &mut App) {
    let key = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", PreviousDay, key),
        KeyBinding::new("right", NextDay, key),
        KeyBinding::new("up", PreviousWeek, key),
        KeyBinding::new("down", NextWeek, key),
        KeyBinding::new("pageup", PreviousPeriod, key),
        KeyBinding::new("pagedown", NextPeriod, key),
        KeyBinding::new("t", GoToday, key),
        KeyBinding::new("m", MonthMode, key),
        KeyBinding::new("w", WeekMode, key),
        KeyBinding::new("d", DayMode, key),
        KeyBinding::new("n", NewEvent, key),
        KeyBinding::new("tab", NextEntry, key),
        KeyBinding::new("shift-tab", PreviousEntry, key),
        KeyBinding::new("enter", EditEntry, key),
        KeyBinding::new("space", ToggleEntry, key),
        KeyBinding::new("o", OpenEntry, key),
        KeyBinding::new("alt-up", EarlierEvent, key),
        KeyBinding::new("alt-down", LaterEvent, key),
        KeyBinding::new("alt-left", EventDayBack, key),
        KeyBinding::new("alt-right", EventDayForward, key),
        KeyBinding::new("alt-shift-up", ShorterEvent, key),
        KeyBinding::new("alt-shift-down", LongerEvent, key),
        KeyBinding::new("escape", Dismiss, key),
    ]);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Month,
    Week,
    Day,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Event(VaultPath),
    Task(TaskKey),
}

/// Um item num dia, pronto para desenhar.
#[derive(Clone, Debug)]
pub struct Item {
    pub source: Source,
    pub kind: EntryKind,
    pub title: SharedString,
    pub start: Option<Time>,
    pub end: Option<Time>,
    pub all_day: bool,
    pub continues_before: bool,
    pub continues_after: bool,
    pub repeats: bool,
    /// Tarefa aberta com prazo vencido; vale para todas as etiquetas dela.
    pub overdue: bool,
}

impl Item {
    /// Minutos ocupados na grade de horas; `None` fica na faixa de dia inteiro.
    pub fn span(&self) -> Option<(i32, i32)> {
        if self.all_day {
            return None;
        }
        let start = self.start.map_or(0, minute_of);
        let end = match self.end {
            Some(end) => minute_of(end),
            None if self.continues_after => DAY_MINUTES,
            None => (start + DEFAULT_LENGTH).min(DAY_MINUTES),
        };
        // Um fim à meia-noite do próprio dia vai até o fim da grade.
        let end = if end < start { DAY_MINUTES } else { end };
        Some((start, end))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragKind {
    Create,
    Move,
    ResizeStart,
    ResizeEnd,
}

#[derive(Clone)]
struct Drag {
    kind: DragKind,
    source: Option<Source>,
    from_day: Date,
    from_minute: i32,
    day: Date,
    minute: i32,
}

impl Drag {
    fn days(&self) -> i32 {
        self.from_day
            .until(self.day)
            .map_or(0, |span| span.get_days())
    }

    fn minutes(&self) -> i32 {
        snap(self.minute - self.from_minute)
    }

    fn moved(&self) -> bool {
        self.days() != 0 || self.minutes() != 0
    }

    /// O evento como ficaria se solto agora.
    fn apply(&self, event: &Event) -> Option<Event> {
        let cross = self.days() * DAY_MINUTES;
        match self.kind {
            DragKind::Create => None,
            DragKind::Move => move_event(event, self.days(), self.minutes()),
            DragKind::ResizeStart => resize_event(event, cross + self.minutes(), 0),
            DragKind::ResizeEnd => resize_event(event, 0, cross + self.minutes()),
        }
    }
}

pub struct CalendarView {
    scan: Entity<VaultScan>,
    tracker: Entity<Tracker>,
    workspace: WeakEntity<Workspace>,
    mode: Mode,
    cursor: Date,
    /// O item escolhido no dia do cursor.
    entry: Option<usize>,
    week_start: WeekStart,
    hour24: bool,
    days: Vec<(Date, Vec<Item>)>,
    drag: Option<Drag>,
    /// Onde a grade de horas foi desenhada, já rolada.
    grid: Rc<Cell<Bounds<Pixels>>>,
    scroll: ScrollHandle,
    options_open: bool,
    /// A nota e o tempo do dia escolhido, lidos fora da thread da interface.
    day_info: Option<day_panel::DayInfo>,
    day_job: Option<Task<()>>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for CalendarView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn add_days(date: Date, days: i64) -> Date {
    date.checked_add(days.days()).unwrap_or(date)
}

fn add_months(date: Date, months: i64) -> Date {
    date.checked_add(months.months()).unwrap_or(date)
}

fn month_name(date: Date) -> SharedString {
    t(&format!("calendar.month.{}", date.month()))
}

fn weekday_name(date: Date) -> SharedString {
    t(&format!(
        "calendar.weekday.{}",
        date.weekday().to_monday_one_offset()
    ))
}

impl CalendarView {
    pub fn new(context: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let scan = vault_scan::shared(cx);
        let tracker = tracking::shared(cx);
        let subscriptions = vec![
            cx.observe(&scan, |this, _, cx| this.refresh(cx)),
            cx.observe_global::<AppState>(|this, cx| this.refresh(cx)),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut view = Self {
            workspace: context.workspace.clone(),
            scan,
            tracker,
            mode: Mode::Month,
            cursor: host::today(cx),
            entry: None,
            week_start: WeekStart::Monday,
            hour24: true,
            days: Vec::new(),
            drag: None,
            grid: Rc::default(),
            scroll: ScrollHandle::new(),
            options_open: false,
            day_info: None,
            day_job: None,
            focus,
            _subscriptions: subscriptions,
        };
        view.scroll
            .set_offset(point(px(0.), px(-FIRST_HOUR * HOUR_HEIGHT)));
        view.refresh(cx);
        view
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn cursor(&self) -> Date {
        self.cursor
    }

    /// Primeiro e último dia mostrados.
    pub fn range(&self) -> (Date, Date) {
        match self.mode {
            Mode::Day => (self.cursor, self.cursor),
            Mode::Week => {
                let week = week_days(self.cursor, self.week_start);
                (week[0], week[6])
            }
            Mode::Month => month_grid(self.cursor.year(), self.cursor.month(), self.week_start)
                .ok()
                .and_then(|weeks| Some((weeks.first()?[0], weeks.last()?[6])))
                .unwrap_or((self.cursor, self.cursor)),
        }
    }

    pub fn items(&self, date: Date) -> &[Item] {
        self.days
            .iter()
            .find(|(day, _)| *day == date)
            .map_or(&[], |(_, items)| items)
    }

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.entry = None;
        self.refresh(cx);
    }

    pub fn select_day(&mut self, date: Date, cx: &mut Context<Self>) {
        self.cursor = date;
        self.entry = None;
        self.refresh(cx);
    }

    fn step_period(&mut self, steps: i64, cx: &mut Context<Self>) {
        let date = match self.mode {
            Mode::Month => add_months(self.cursor, steps),
            Mode::Week => add_days(self.cursor, steps * 7),
            Mode::Day => add_days(self.cursor, steps),
        };
        self.select_day(date, cx);
    }

    /// Relê os dias mostrados. Durante um arraste, o evento aparece onde
    /// ficaria.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.week_start = week_start(host::setting(cx, "week_start").as_ref());
        self.hour24 = hour24(host::setting(cx, "time_format").as_ref());
        let (from, to) = self.range();
        let scan = self.scan.read(cx);
        let mut events = Vec::new();
        let mut repeats = HashMap::new();
        for (path, event) in event_facts::events(scan) {
            let dragged = self.drag.as_ref().filter(|drag| {
                matches!(&drag.source, Some(Source::Event(known)) if known == path) && drag.moved()
            });
            let event = dragged
                .and_then(|drag| drag.apply(event))
                .unwrap_or_else(|| event.clone());
            repeats.insert(
                path.as_str().to_owned(),
                (path.clone(), event.repeat.is_some()),
            );
            events.push((path.as_str().to_owned(), event));
        }
        let mut tasks = Vec::new();
        let mut known = Vec::new();
        let today = host::today(cx);
        for task in task_facts::shown_tasks(scan) {
            if task.status == Status::Cancelled {
                continue;
            }
            let (due, scheduled) = (task.fields.due, task.fields.scheduled);
            let overdue = task.status.is_open() && due.is_some_and(|due| due < today);
            let dates = [due, scheduled.filter(|date| Some(*date) != due)];
            let Some(key) = TaskKey::of(task) else {
                continue;
            };
            for date in dates.into_iter().flatten() {
                if date < from || date > to {
                    continue;
                }
                tasks.push(DatedTask {
                    // A ordem das notas e das linhas, para o dia ficar estável.
                    id: format!("{:08}", known.len()),
                    date,
                    time: None,
                    done: !task.status.is_open(),
                });
                known.push((key.clone(), task.description.clone(), overdue));
            }
        }
        self.days = day_entries(&events, &tasks, from, to)
            .into_iter()
            .map(|day| {
                let items = day
                    .entries
                    .into_iter()
                    .filter_map(|entry| {
                        let (source, title, repeating, overdue) = match entry.kind {
                            EntryKind::Task { .. } => {
                                let (key, title, overdue) =
                                    known.get(entry.id.parse::<usize>().ok()?)?;
                                (Source::Task(key.clone()), title.clone(), false, *overdue)
                            }
                            _ => {
                                let (path, repeating) = repeats.get(&entry.id)?;
                                let title = path.stem().to_owned();
                                (Source::Event(path.clone()), title, *repeating, false)
                            }
                        };
                        Some(Item {
                            source,
                            kind: entry.kind,
                            title: title.into(),
                            start: entry.start,
                            end: entry.end,
                            all_day: entry.all_day,
                            continues_before: entry.continues_before,
                            continues_after: entry.continues_after,
                            repeats: repeating,
                            overdue,
                        })
                    })
                    .collect();
                (day.date, items)
            })
            .collect();
        if self
            .entry
            .is_some_and(|entry| entry >= self.items(self.cursor).len())
        {
            self.entry = None;
        }
        if self.mode == Mode::Month {
            self.load_day(cx);
        }
        cx.notify();
    }

    fn selected(&self) -> Option<Item> {
        self.items(self.cursor).get(self.entry?).cloned()
    }

    fn cycle(&mut self, step: isize, cx: &mut Context<Self>) {
        let count = self.items(self.cursor).len() as isize;
        if count == 0 {
            return;
        }
        let next = match self.entry {
            Some(entry) => (entry as isize + step).rem_euclid(count),
            None if step > 0 => 0,
            None => count - 1,
        };
        self.entry = Some(next as usize);
        cx.notify();
    }
}

impl Render for CalendarView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &PreviousDay, _, cx| {
                this.select_day(add_days(this.cursor, -1), cx);
            }))
            .on_action(cx.listener(|this, _: &NextDay, _, cx| {
                this.select_day(add_days(this.cursor, 1), cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousWeek, _, cx| {
                this.select_day(add_days(this.cursor, -7), cx);
            }))
            .on_action(cx.listener(|this, _: &NextWeek, _, cx| {
                this.select_day(add_days(this.cursor, 7), cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousPeriod, _, cx| this.step_period(-1, cx)))
            .on_action(cx.listener(|this, _: &NextPeriod, _, cx| this.step_period(1, cx)))
            .on_action(cx.listener(|this, _: &GoToday, _, cx| {
                let today = host::today(cx);
                this.select_day(today, cx);
            }))
            .on_action(cx.listener(|this, _: &MonthMode, _, cx| this.set_mode(Mode::Month, cx)))
            .on_action(cx.listener(|this, _: &WeekMode, _, cx| this.set_mode(Mode::Week, cx)))
            .on_action(cx.listener(|this, _: &DayMode, _, cx| this.set_mode(Mode::Day, cx)))
            .on_action(cx.listener(|this, _: &NewEvent, window, cx| {
                let event = Self::proposal(this.cursor);
                this.create(event, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextEntry, _, cx| this.cycle(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousEntry, _, cx| this.cycle(-1, cx)))
            .on_action(
                cx.listener(|this, _: &EditEntry, window, cx| match this.selected() {
                    Some(item) => this.activate(item.source, window, cx),
                    None => {
                        let event = Self::proposal(this.cursor);
                        this.create(event, window, cx);
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleEntry, window, cx| {
                if let Some(Source::Task(key)) = this.selected().map(|item| item.source) {
                    this.toggle_task(&key, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenEntry, window, cx| {
                if let Some(item) = this.selected() {
                    this.open_note(item.source, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &EarlierEvent, window, cx| {
                this.nudge(DragKind::Move, 0, -15, window, cx);
            }))
            .on_action(cx.listener(|this, _: &LaterEvent, window, cx| {
                this.nudge(DragKind::Move, 0, 15, window, cx);
            }))
            .on_action(cx.listener(|this, _: &EventDayBack, window, cx| {
                this.nudge(DragKind::Move, -1, 0, window, cx);
            }))
            .on_action(cx.listener(|this, _: &EventDayForward, window, cx| {
                this.nudge(DragKind::Move, 1, 0, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShorterEvent, window, cx| {
                this.nudge(DragKind::ResizeEnd, 0, -15, window, cx);
            }))
            .on_action(cx.listener(|this, _: &LongerEvent, window, cx| {
                this.nudge(DragKind::ResizeEnd, 0, 15, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                this.drag = None;
                this.entry = None;
                this.refresh(cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.finish_drag(window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.drag.take().is_some() {
                        this.refresh(cx);
                    }
                }),
            )
            .child(self.render_header(cx))
            .when(self.options_open, |view| {
                view.child(self.render_options(cx))
            })
            .map(|view| match self.mode {
                Mode::Month => view.child(
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .items_stretch()
                        .child(self.render_month(cx))
                        .child(self.render_day_panel(cx)),
                ),
                Mode::Week | Mode::Day => view.child(self.render_hours(cx)),
            })
            .child(
                scriba_shell::keycaps::hints_bar(HINTS_BAR_INSET, cx).child(self.render_hints(cx)),
            )
    }
}
