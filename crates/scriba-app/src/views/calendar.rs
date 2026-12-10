//! Calendário (v0.5): mês, semana e dia, com eventos, alarmes e tarefas com
//! data. Arrastar cria, move e redimensiona; o teclado faz o mesmo.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::ToSpan as _;
use jiff::civil::{Date, Time};
use scriba_core::tasks::Status;
use scriba_core::time::calendar::{
    DatedTask, EntryKind, WeekStart, day_entries, month_grid, week_days,
};
use scriba_core::time::events::{Event, When};
use scriba_core::vault::VaultPath;

use super::calendar_model::{
    DAY_MINUTES, DEFAULT_LENGTH, columns, format_time, hour24, minute_of, move_event, resize_event,
    snap, time_at, week_start,
};
use super::edit::{self, TaskChange, TaskKey};
use super::event_dialog::{Target, change_event, open_event_dialog};
use super::{Services, host, notice};
use crate::app::AppState;
use crate::i18n::{t, tf};
use crate::workspace::Workspace;
use crate::workspace::panels::PanelContext;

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

const CONTEXT: &str = "Calendar";
const HOUR_HEIGHT: f32 = 44.;
const GUTTER: f32 = 56.;
/// Itens mostrados numa célula do mês antes do "+n".
const MONTH_ITEMS: usize = 3;
/// A que hora a grade abre.
const FIRST_HOUR: f32 = 7.;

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
    services: Services,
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
        let services = cx.global::<Services>().clone();
        let subscriptions = vec![
            cx.observe(&services.scan, |this, _, cx| this.refresh(cx)),
            cx.observe_global::<AppState>(|this, cx| this.refresh(cx)),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut view = Self {
            workspace: context.workspace.clone(),
            services,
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
            focus,
            _subscriptions: subscriptions,
        };
        // A folga deixa o rótulo da primeira hora inteiro.
        view.scroll
            .set_offset(point(px(0.), px(8. - FIRST_HOUR * HOUR_HEIGHT)));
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
        let scan = self.services.scan.read(cx);
        let mut events = Vec::new();
        let mut repeats = HashMap::new();
        for (path, event) in scan.events() {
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
        for task in scan.tasks() {
            if task.status == Status::Cancelled {
                continue;
            }
            let (due, scheduled) = (task.fields.due, task.fields.scheduled);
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
                known.push((key.clone(), task.description.clone()));
            }
        }
        self.days = day_entries(&events, &tasks, from, to)
            .into_iter()
            .map(|day| {
                let items = day
                    .entries
                    .into_iter()
                    .filter_map(|entry| {
                        let (source, title, repeating) = match entry.kind {
                            EntryKind::Task { .. } => {
                                let (key, title) = known.get(entry.id.parse::<usize>().ok()?)?;
                                (Source::Task(key.clone()), title.clone(), false)
                            }
                            _ => {
                                let (path, repeating) = repeats.get(&entry.id)?;
                                let title = path.stem().to_owned();
                                (Source::Event(path.clone()), title, *repeating)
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

    /// O evento novo que o diálogo propõe para um dia.
    fn proposal(&self, date: Date) -> Event {
        if self.mode == Mode::Month {
            return Event::new(When::Date(date));
        }
        Self::timed_proposal(date, 9 * 60, 10 * 60)
    }

    fn timed_proposal(date: Date, start: i32, end: i32) -> Event {
        let mut event = Event::new(When::DateTime(date.to_datetime(time_at(start))));
        event.end = Some(if end >= DAY_MINUTES {
            When::DateTime(add_days(date, 1).to_datetime(Time::midnight()))
        } else {
            When::DateTime(date.to_datetime(time_at(end)))
        });
        event
    }

    fn create(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        open_event_dialog(Target::New(event), window, cx);
    }

    /// Clique ou Enter num item: o evento abre no diálogo; a tarefa, na nota.
    fn activate(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        match source {
            Source::Event(path) => {
                open_event_dialog(Target::Existing(path), window, cx);
            }
            Source::Task(_) => self.open_note(source, window, cx),
        }
    }

    fn open_note(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |workspace, cx| match source {
                Source::Event(path) => workspace.open_at(&path, None, window, cx),
                Source::Task(key) => {
                    workspace.open_line(&key.path, key.line, None, window, cx);
                }
            })
            .ok();
    }

    fn toggle_task(&mut self, key: &TaskKey, window: &mut Window, cx: &mut Context<Self>) {
        let result = self.workspace.update(cx, |workspace, cx| {
            edit::edit_task(workspace, key, &TaskChange::Toggle, window, cx)
        });
        match result {
            Ok(Ok(applied)) => {
                if applied.unsupported_rule.is_some() {
                    notice(window, cx, "tasks.notice.rule");
                }
                if applied.delete_requested {
                    notice(window, cx, "tasks.notice.kept");
                }
            }
            Ok(Err(error)) => notice(window, cx, error.key()),
            Err(_) => {}
        }
        self.refresh(cx);
    }

    fn change(
        &mut self,
        path: &VaultPath,
        change: impl FnOnce(&Event) -> Option<Event>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.workspace.update(cx, |workspace, cx| {
            change_event(workspace, path, change, window, cx)
        });
        if let Ok(Err(key)) = result {
            notice(window, cx, key);
        }
        self.refresh(cx);
    }

    /// Move ou redimensiona pelo teclado o evento escolhido.
    fn nudge(
        &mut self,
        kind: DragKind,
        days: i64,
        minutes: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Source::Event(path)) = self.selected().map(|item| item.source) else {
            return;
        };
        let drag = Drag {
            kind,
            source: None,
            from_day: self.cursor,
            from_minute: 0,
            day: add_days(self.cursor, days),
            minute: minutes,
        };
        self.change(&path, |event| drag.apply(event), window, cx);
        if days != 0 {
            // A escolha acompanha o evento.
            self.cursor = drag.day;
            self.refresh(cx);
            self.entry = self
                .items(self.cursor)
                .iter()
                .position(|item| matches!(&item.source, Source::Event(known) if *known == path));
        }
    }

    fn start_drag(
        &mut self,
        kind: DragKind,
        source: Option<Source>,
        day: Date,
        minute: i32,
        cx: &mut Context<Self>,
    ) {
        self.cursor = day;
        self.entry = source.as_ref().and_then(|source| {
            self.items(day)
                .iter()
                .position(|item| item.source == *source)
        });
        self.drag = Some(Drag {
            kind,
            source,
            from_day: day,
            from_minute: minute,
            day,
            minute,
        });
        cx.notify();
    }

    fn drag_to(&mut self, day: Date, minute: i32, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        let before = (drag.day, drag.minutes());
        drag.day = day;
        drag.minute = minute;
        if before != (drag.day, drag.minutes()) {
            self.refresh(cx);
        }
    }

    fn finish_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        match (&drag.source, drag.kind) {
            (_, DragKind::Create) => self.create_from(&drag, window, cx),
            (Some(source), _) if !drag.moved() => {
                if drag.kind == DragKind::Move {
                    self.activate(source.clone(), window, cx);
                }
            }
            (Some(Source::Event(path)), _) => {
                let path = path.clone();
                self.change(&path, |event| drag.apply(event), window, cx);
            }
            // Tarefas não se arrastam: a data delas se muda no painel.
            _ => {}
        }
        self.refresh(cx);
    }

    fn create_from(&mut self, drag: &Drag, window: &mut Window, cx: &mut Context<Self>) {
        let (first, last) = (drag.from_day.min(drag.day), drag.from_day.max(drag.day));
        if self.mode == Mode::Month {
            let mut event = Event::new(When::Date(first));
            event.end = (last > first).then_some(When::Date(last));
            return self.create(event, window, cx);
        }
        let (from, to) = (drag.from_minute, drag.minute);
        let (start, end) = if drag.minutes() == 0 {
            // Um clique: uma hora a partir do quarto de hora clicado.
            let start = (from - from.rem_euclid(15)).min(DAY_MINUTES - DEFAULT_LENGTH);
            (start, start + DEFAULT_LENGTH)
        } else {
            (snap(from.min(to)), snap(from.max(to)))
        };
        let event = Self::timed_proposal(drag.from_day, start, end);
        self.create(event, window, cx);
    }

    /// O minuto do dia sob a posição, na grade de horas.
    fn minute_at(&self, position: Point<Pixels>) -> i32 {
        let top = self.grid.get().origin.y;
        let minutes = f32::from(position.y - top) / HOUR_HEIGHT * 60.;
        (minutes as i32).clamp(0, DAY_MINUTES)
    }

    pub fn title(&self) -> String {
        let cursor = self.cursor;
        match self.mode {
            Mode::Month => format!("{} {}", month_name(cursor), cursor.year()),
            Mode::Week => {
                let (from, to) = self.range();
                if from.month() == to.month() {
                    format!(
                        "{}–{} {} {}",
                        from.day(),
                        to.day(),
                        month_name(to),
                        to.year()
                    )
                } else {
                    format!(
                        "{} {} – {} {} {}",
                        from.day(),
                        month_name(from),
                        to.day(),
                        month_name(to),
                        to.year()
                    )
                }
            }
            Mode::Day => format!(
                "{}, {} {} {}",
                weekday_name(cursor),
                cursor.day(),
                month_name(cursor),
                cursor.year()
            ),
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let modes = [
            (Mode::Month, "calendar.mode.month"),
            (Mode::Week, "calendar.mode.week"),
            (Mode::Day, "calendar.mode.day"),
        ];
        let wrap = |selector: &'static str, button: Button| {
            div()
                .debug_selector(move || selector.to_owned())
                .child(button)
        };
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .flex_wrap()
            .child(wrap(
                "cal-previous",
                Button::new("cal-previous")
                    .xsmall()
                    .ghost()
                    .icon(IconName::ChevronLeft)
                    .tooltip(t("calendar.previous"))
                    .on_click(cx.listener(|this, _, _, cx| this.step_period(-1, cx))),
            ))
            .child(wrap(
                "cal-today",
                Button::new("cal-today")
                    .xsmall()
                    .outline()
                    .label(t("calendar.today"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let today = host::today(cx);
                        this.select_day(today, cx);
                    })),
            ))
            .child(wrap(
                "cal-next",
                Button::new("cal-next")
                    .xsmall()
                    .ghost()
                    .icon(IconName::ChevronRight)
                    .tooltip(t("calendar.next"))
                    .on_click(cx.listener(|this, _, _, cx| this.step_period(1, cx))),
            ))
            .child(
                div()
                    .ml_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title()),
            )
            .child(div().flex_1())
            .children(modes.map(|(mode, key)| {
                let button = Button::new(key)
                    .xsmall()
                    .ghost()
                    .label(t(key))
                    .selected(self.mode == mode)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_mode(mode, cx)));
                wrap(key, button)
            }))
            .child(wrap(
                "cal-new",
                Button::new("cal-new")
                    .xsmall()
                    .primary()
                    .icon(IconName::Plus)
                    .label(t("calendar.new"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let event = this.proposal(this.cursor);
                        this.create(event, window, cx);
                    })),
            ))
            .child(wrap(
                "cal-options",
                Button::new("cal-options")
                    .xsmall()
                    .ghost()
                    .icon(IconName::Settings2)
                    .tooltip(t("calendar.settings"))
                    .selected(self.options_open)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.options_open = !this.options_open;
                        cx.notify();
                    })),
            ))
    }

    fn render_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let choice = |id: &'static str,
                      label: &str,
                      on: bool,
                      setting: &'static str,
                      value: &'static str| {
            div().debug_selector(move || id.to_owned()).child(
                Button::new(id)
                    .xsmall()
                    .outline()
                    .label(t(label))
                    .selected(on)
                    .on_click(move |_, _, cx| host::set_setting(cx, setting, value.into())),
            )
        };
        let monday = self.week_start == WeekStart::Monday;
        h_flex()
            .gap_2()
            .px_3()
            .pb_2()
            .flex_wrap()
            .text_xs()
            .child(div().text_color(muted).child(t("calendar.week_start")))
            .child(choice(
                "cal-monday",
                "calendar.week_start.monday",
                monday,
                "week_start",
                "monday",
            ))
            .child(choice(
                "cal-sunday",
                "calendar.week_start.sunday",
                !monday,
                "week_start",
                "sunday",
            ))
            .child(
                div()
                    .ml_3()
                    .text_color(muted)
                    .child(t("calendar.time_format")),
            )
            .child(choice(
                "cal-24h",
                "calendar.time_format.24",
                self.hour24,
                "time_format",
                "24h",
            ))
            .child(choice(
                "cal-12h",
                "calendar.time_format.12",
                !self.hour24,
                "time_format",
                "12h",
            ))
    }

    /// Um item como etiqueta (mês e faixa de dia inteiro).
    fn render_chip(
        &self,
        date: Date,
        index: usize,
        item: &Item,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let selected = date == self.cursor && self.entry == Some(index);
        let done = item.kind == (EntryKind::Task { done: true });
        let (background, icon) = match item.kind {
            EntryKind::Event => (theme.primary.opacity(0.18), None),
            EntryKind::Alarm => (theme.warning.opacity(0.2), Some(IconName::Bell)),
            EntryKind::Task { .. } => (theme.muted, None),
        };
        let time = item
            .start
            .filter(|_| !item.all_day)
            .map(|time| format_time(time, self.hour24));
        let source = item.source.clone();
        let task = match &item.source {
            Source::Task(key) => Some(key.clone()),
            Source::Event(_) => None,
        };
        let name = format!("cal-item-{date}-{index}");
        h_flex()
            .id(SharedString::from(name.clone()))
            .debug_selector(move || name)
            .gap_1()
            .items_center()
            .px_1()
            .h(px(20.))
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(px(4.))
            .bg(background)
            .border_1()
            .border_color(if selected {
                theme.primary
            } else {
                transparent_black()
            })
            .text_xs()
            .cursor_pointer()
            .when(done, |chip| chip.text_color(theme.muted_foreground))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.start_drag(DragKind::Move, Some(source.clone()), date, 0, cx);
                }),
            )
            .when_some(task, |chip, key| {
                let check = format!("cal-check-{date}-{index}");
                chip.child(
                    div()
                        .debug_selector(move || check)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            Checkbox::new(("cal-check", index))
                                .xsmall()
                                .checked(done)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.toggle_task(&key, window, cx);
                                })),
                        ),
                )
            })
            .when_some(icon, |chip, icon| chip.child(Icon::new(icon).xsmall()))
            .when_some(time, |chip, time| {
                chip.child(
                    div()
                        .flex_shrink_0()
                        .text_color(theme.muted_foreground)
                        .child(time),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(done, |title| title.line_through())
                    .child(item.title.clone()),
            )
            .when(item.repeats, |chip| {
                chip.child(Icon::new(IconName::Repeat).xsmall())
            })
            .into_any_element()
    }

    fn day_number(&self, date: Date, today: Date, cx: &App) -> Div {
        let theme = cx.theme();
        let faded = self.mode == Mode::Month && date.month() != self.cursor.month();
        div()
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_xs()
            .when(faded, |day| day.text_color(theme.muted_foreground))
            .when(date == today, |day| {
                day.bg(theme.primary).text_color(theme.primary_foreground)
            })
            .child(date.day().to_string())
    }

    /// Se o dia está dentro do intervalo sendo criado por arraste.
    fn creating(&self, date: Date) -> bool {
        self.drag.as_ref().is_some_and(|drag| {
            drag.kind == DragKind::Create
                && date >= drag.from_day.min(drag.day)
                && date <= drag.from_day.max(drag.day)
        })
    }

    fn render_month(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let today = host::today(cx);
        let border = cx.theme().border;
        let dates: Vec<Date> = self.days.iter().map(|(date, _)| *date).collect();
        let weeks: Vec<&[Date]> = dates.chunks(7).collect();
        let header = h_flex().border_b_1().border_color(border).children(
            weeks
                .first()
                .into_iter()
                .flat_map(|week| week.iter())
                .map(|date| {
                    div()
                        .flex_1()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(weekday_name(*date))
                }),
        );
        let mut grid = v_flex().flex_1().min_h_0();
        for week in weeks {
            let mut row = h_flex().flex_1().min_h(px(88.)).items_stretch();
            for &date in week {
                let items = self.items(date).to_vec();
                let hidden = items.len().saturating_sub(MONTH_ITEMS);
                let selected = date == self.cursor;
                let chips: Vec<AnyElement> = items
                    .iter()
                    .enumerate()
                    .take(MONTH_ITEMS)
                    .map(|(index, item)| self.render_chip(date, index, item, cx))
                    .collect();
                let theme = cx.theme();
                let name = format!("cal-day-{date}");
                row = row.child(
                    v_flex()
                        .id(SharedString::from(name.clone()))
                        .debug_selector(move || name)
                        .flex_1()
                        .flex_basis(px(0.))
                        .min_w_0()
                        .overflow_hidden()
                        .gap_0p5()
                        .p_1()
                        .border_r_1()
                        .border_b_1()
                        .border_color(border)
                        .when(selected, |cell| cell.bg(theme.accent))
                        .when(self.creating(date), |cell| {
                            cell.bg(theme.primary.opacity(0.15))
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.start_drag(DragKind::Create, None, date, 0, cx);
                            }),
                        )
                        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.drag_to(date, 0, cx);
                            }
                        }))
                        .child(self.day_number(date, today, cx))
                        .children(chips)
                        .when(hidden > 0, |cell| {
                            let more = tf("calendar.more", &[("count", &hidden.to_string())]);
                            cell.child(
                                div()
                                    .id(SharedString::from(format!("cal-more-{date}")))
                                    .px_1()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.mode = Mode::Day;
                                            this.select_day(date, cx);
                                        }),
                                    )
                                    .child(more),
                            )
                        }),
                );
            }
            grid = grid.child(row);
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(border)
            .child(header)
            .child(grid)
    }

    /// Um item com hora, posicionado na coluna do dia.
    fn render_block(
        &self,
        date: Date,
        index: usize,
        item: &Item,
        span: (i32, i32),
        (column, of): (usize, usize),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (primary, muted) = (theme.primary, theme.muted_foreground);
        let background = theme.background;
        let (start, end) = span;
        let top = start as f32 / 60. * HOUR_HEIGHT;
        // Curto demais não daria para ler nem pegar.
        let height = ((end - start).max(24) as f32 / 60. * HOUR_HEIGHT).max(18.);
        let selected = date == self.cursor && self.entry == Some(index);
        let color = match item.kind {
            EntryKind::Alarm => theme.warning,
            _ => primary,
        };
        let time = |minute: i32| format_time(time_at(minute), self.hour24);
        let times = if item.kind == EntryKind::Alarm {
            time(start)
        } else {
            format!("{} – {}", time(start), time(end))
        };
        let source = item.source.clone();
        let resizable = item.kind == EntryKind::Event;
        let handle = |edge: DragKind, cx: &mut Context<Self>| {
            let source = item.source.clone();
            let side = if edge == DragKind::ResizeStart {
                "start"
            } else {
                "end"
            };
            let name = format!("cal-resize-{side}-{date}-{index}");
            div()
                .debug_selector(move || name)
                .absolute()
                .left_0()
                .right_0()
                .h(px(5.))
                .when(edge == DragKind::ResizeStart, |handle| handle.top_0())
                .when(edge == DragKind::ResizeEnd, |handle| handle.bottom_0())
                .cursor_row_resize()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        let minute = this.minute_at(event.position);
                        this.start_drag(edge, Some(source.clone()), date, minute, cx);
                    }),
                )
        };
        let top_handle =
            (resizable && !item.continues_before).then(|| handle(DragKind::ResizeStart, cx));
        let bottom_handle =
            (resizable && !item.continues_after).then(|| handle(DragKind::ResizeEnd, cx));
        let name = format!("cal-item-{date}-{index}");
        div()
            .id(SharedString::from(name.clone()))
            .debug_selector(move || name)
            .absolute()
            .top(px(top))
            .h(px(height))
            .left(relative(column as f32 / of as f32))
            .w(relative(1. / of as f32))
            .px_px()
            // Fundo opaco por baixo da cor: a linha do agora e as das horas
            // passam por trás do bloco em vez de riscar o título.
            .child(
                div().size_full().rounded(px(4.)).bg(background).child(
                    v_flex()
                        .size_full()
                        .overflow_hidden()
                        .px_1()
                        .rounded(px(4.))
                        .bg(color.opacity(0.18))
                        .border_1()
                        .border_color(if selected {
                            primary
                        } else {
                            color.opacity(0.5)
                        })
                        .text_xs()
                        .child(div().truncate().child(item.title.clone()))
                        // Em bloco curto só cabe o título.
                        .when(height >= 34., |block| {
                            block.child(div().truncate().text_color(muted).child(times))
                        }),
                ),
            )
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let minute = this.minute_at(event.position);
                    this.start_drag(DragKind::Move, Some(source.clone()), date, minute, cx);
                }),
            )
            .children(top_handle)
            .children(bottom_handle)
            .into_any_element()
    }

    fn render_hours(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx);
        let today = now.date();
        let theme_border = cx.theme().border;
        let muted = cx.theme().muted_foreground;
        let dates: Vec<Date> = self.days.iter().map(|(date, _)| *date).collect();
        let hour24 = self.hour24;

        let mut head = h_flex()
            .items_stretch()
            .border_b_1()
            .border_color(theme_border)
            .child(div().w(px(GUTTER)).flex_shrink_0());
        let mut all_day = h_flex()
            .items_stretch()
            .border_b_1()
            .border_color(theme_border)
            .child(
                div()
                    .w(px(GUTTER))
                    .flex_shrink_0()
                    .px_1()
                    .py_1()
                    .text_xs()
                    .text_color(muted)
                    .child(t("calendar.all_day")),
            );
        for &date in &dates {
            let selected = date == self.cursor;
            head = head.child(
                h_flex()
                    .id(SharedString::from(format!("cal-head-{date}")))
                    .flex_1()
                    .flex_basis(px(0.))
                    .justify_center()
                    .gap_1()
                    .py_1()
                    .text_xs()
                    .cursor_pointer()
                    .when(selected, |head| head.bg(cx.theme().accent))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_day(date, cx)))
                    .child(div().text_color(muted).child(weekday_name(date)))
                    .child(self.day_number(date, today, cx)),
            );
            let chips: Vec<AnyElement> = self
                .items(date)
                .to_vec()
                .iter()
                .enumerate()
                .filter(|(_, item)| item.all_day)
                .map(|(index, item)| self.render_chip(date, index, item, cx))
                .collect();
            let name = format!("cal-day-{date}");
            all_day = all_day.child(
                v_flex()
                    .id(SharedString::from(name.clone()))
                    .debug_selector(move || name)
                    .flex_1()
                    .flex_basis(px(0.))
                    .min_w_0()
                    .min_h(px(26.))
                    .gap_0p5()
                    .p_0p5()
                    .border_l_1()
                    .border_color(theme_border)
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        let in_row = this.drag.as_ref().is_some_and(|drag| {
                            drag.from_minute == 0 && drag.kind == DragKind::Move
                        });
                        if in_row && event.pressed_button == Some(MouseButton::Left) {
                            this.drag_to(date, 0, cx);
                        }
                    }))
                    .children(chips),
            );
        }

        let gutter = div()
            .relative()
            .w(px(GUTTER))
            .flex_shrink_0()
            .h(px(24. * HOUR_HEIGHT))
            .children((1..24).map(|hour| {
                div()
                    .absolute()
                    .top(px(f32::from(hour as u8) * HOUR_HEIGHT - 8.))
                    .right_1()
                    .text_xs()
                    .text_color(muted)
                    .child(format_time(time_at(hour * 60), hour24))
            }));

        let grid_bounds = self.grid.clone();
        let mut grid = h_flex()
            .relative()
            .flex_1()
            .items_stretch()
            .h(px(24. * HOUR_HEIGHT))
            .child(
                canvas(move |bounds, _, _| grid_bounds.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            );
        for &date in &dates {
            let items = self.items(date).to_vec();
            let timed: Vec<(usize, (i32, i32))> = items
                .iter()
                .enumerate()
                .filter_map(|(index, item)| Some((index, item.span()?)))
                .collect();
            let spans: Vec<(i32, i32)> = timed
                .iter()
                // Itens curtos ocupam na tela mais do que duram.
                .map(|(_, (start, end))| (*start, (*end).max(*start + 24)))
                .collect();
            let layout = columns(&spans);
            let blocks: Vec<AnyElement> = timed
                .iter()
                .zip(layout)
                .map(|(&(index, span), place)| {
                    self.render_block(date, index, &items[index], span, place, cx)
                })
                .collect();
            let creating = self
                .drag
                .as_ref()
                .filter(|drag| drag.kind == DragKind::Create && drag.from_day == date)
                .filter(|drag| drag.minutes() != 0)
                .map(|drag| {
                    let from = snap(drag.from_minute.min(drag.minute));
                    let to = snap(drag.from_minute.max(drag.minute));
                    (from, to)
                });
            let theme = cx.theme();
            let name = format!("cal-column-{date}");
            grid = grid.child(
                div()
                    .id(SharedString::from(name.clone()))
                    .debug_selector(move || name)
                    .relative()
                    .flex_1()
                    .flex_basis(px(0.))
                    .min_w_0()
                    .h_full()
                    .border_l_1()
                    .border_color(theme_border)
                    .children((1..24u8).map(|hour| {
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(f32::from(hour) * HOUR_HEIGHT))
                            .h(px(1.))
                            .bg(theme_border)
                    }))
                    .when_some(creating, |column, (from, to)| {
                        column.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(px(from as f32 / 60. * HOUR_HEIGHT))
                                .h(px((to - from).max(15) as f32 / 60. * HOUR_HEIGHT))
                                .rounded(px(4.))
                                .bg(theme.primary.opacity(0.25)),
                        )
                    })
                    .when(date == today, |column| {
                        let minute = minute_of(now.time());
                        column.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(px(minute as f32 / 60. * HOUR_HEIGHT))
                                .h(px(1.))
                                .bg(theme.danger),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            let minute = this.minute_at(event.position);
                            this.start_drag(DragKind::Create, None, date, minute, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            let minute = this.minute_at(event.position);
                            this.drag_to(date, minute, cx);
                        }
                    }))
                    .children(blocks),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(theme_border)
            .child(head)
            .child(all_day)
            .child(
                div()
                    .id("cal-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(h_flex().items_start().child(gutter).child(grid)),
            )
    }
}

impl Render for CalendarView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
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
                let event = this.proposal(this.cursor);
                this.create(event, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextEntry, _, cx| this.cycle(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousEntry, _, cx| this.cycle(-1, cx)))
            .on_action(
                cx.listener(|this, _: &EditEntry, window, cx| match this.selected() {
                    Some(item) => this.activate(item.source, window, cx),
                    None => {
                        let event = this.proposal(this.cursor);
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
                Mode::Month => view.child(self.render_month(cx)),
                Mode::Week | Mode::Day => view.child(self.render_hours(cx)),
            })
            .child(
                div()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(muted)
                    .truncate()
                    .child(t("calendar.hint")),
            )
    }
}
