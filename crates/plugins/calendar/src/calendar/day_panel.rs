//! O painel do dia, à direita do mês: eventos, tarefas com prazo, a nota do
//! dia e o tempo registrado no dia escolhido.

use std::path::{Path, PathBuf};

use scriba_features::time::daily_path;
use scriba_features::time::timelog::{Session, read_range};

use super::*;
use scriba_plugin_tasks::task_panel::labels::repeat_label;
use scriba_plugin_tracking::report_view::clip;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::language;
use scriba_shell::plugins::is_on;
use scriba_shell::theme::metrics::{
    CAL_PANEL, CAL_PANEL_EVENT, CAL_PANEL_TASK, CAL_PANEL_TIME, CANVAS_LINE_HEIGHT, SPACE_1P5,
    SPACE_2, SPACE_2P5, SPACE_4, SPACE_5, TASK_CHECKBOX, TEXT_BODY, TEXT_CAPTION, TEXT_SMALL,
};
use scriba_shell::ui::check::check_box;
use scriba_shell::ui::time::short_duration;
use scriba_shell::views::header::outline_button;

/// O que o painel mostra do dia além dos itens: a nota diária e o tempo.
pub(super) struct DayInfo {
    date: Date,
    /// Onde o tempo foi lido; `None` sem vault ou sem Tempo por tarefa.
    root: Option<PathBuf>,
    note: Option<VaultPath>,
    seconds: i64,
    sessions: usize,
}

/// A nota diária de `date`, quando ela já existe.
fn daily_note_on(workspace: &Workspace, date: Date, cx: &App) -> Option<VaultPath> {
    let fs = workspace.fs(cx)?;
    let config = workspace.store().read(cx).config();
    let when = date.to_datetime(Time::midnight());
    let path = daily_path(&config.daily_folder, &config.daily_format, when)?;
    fs.modified(&path).is_some().then_some(path)
}

/// O título de uma seção do painel.
fn section(key: &str, cx: &App) -> Div {
    div()
        .pt(zoomed(cx, 14.))
        .pb(zoomed(cx, SPACE_1P5))
        .text_size(zoomed(cx, TEXT_CAPTION))
        .text_color(cx.theme().muted_foreground)
        .child(t(key))
}

impl CalendarView {
    /// Relê a nota e o tempo do dia escolhido, se o dia ou o registro mudou.
    pub(super) fn load_day(&mut self, cx: &mut Context<Self>) {
        let date = self.cursor;
        let root = self.tracker.read(cx).root().map(Path::to_owned);
        if self
            .day_info
            .as_ref()
            .is_some_and(|info| info.date == date && info.root == root)
        {
            return;
        }
        self.day_job = Some(cx.spawn(async move |this, cx| {
            let from = root.clone();
            let read = cx.background_spawn(async move {
                from.and_then(|root| read_range(&root, date, date).ok())
                    .unwrap_or_default()
            });
            let sessions = read.await;
            this.update(cx, |this, cx| {
                let tz = host::now(cx).time_zone().clone();
                let sessions = clip(&sessions, date, date, &tz);
                let note = this
                    .workspace
                    .upgrade()
                    .and_then(|workspace| daily_note_on(workspace.read(cx), date, cx));
                this.day_info = Some(DayInfo {
                    date,
                    root,
                    note,
                    seconds: sessions.iter().map(Session::seconds).sum(),
                    sessions: sessions.len(),
                });
                cx.notify();
            })
            .ok();
        }));
    }

    /// A linha de baixo de um evento: a repetição, ou o fim e o lembrete.
    fn event_detail(&self, path: &VaultPath, item: &Item, cx: &App) -> Option<SharedString> {
        let scan = self.scan.read(cx);
        let (_, event) = event_facts::events(scan).find(|(known, _)| *known == path)?;
        if let Some(repeat) = &event.repeat {
            let mut rule = *repeat;
            rule.until = None;
            let rule = repeat_label(language(), &rule.to_string());
            return Some(tf("calendar.panel.repeats", &[("rule", &rule)]));
        }
        let mut parts: Vec<SharedString> = Vec::new();
        if let Some(end) = item.end.filter(|_| !item.all_day) {
            let end = format_time(end, self.hour24);
            parts.push(tf("calendar.panel.until", &[("time", &end)]));
        }
        if let Some(minutes) = event.reminders.first() {
            let minutes = minutes.to_string();
            parts.push(tf("calendar.panel.reminder", &[("minutes", &minutes)]));
        }
        (!parts.is_empty()).then(|| parts.join(" · ").into())
    }

    pub(super) fn render_day_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let date = self.cursor;
        let today = host::today(cx);
        let theme = cx.theme();
        let (muted, foreground, link) = (theme.muted_foreground, theme.foreground, theme.link);
        let (border, background) = (theme.border, theme.sidebar);
        let items = self.items(date).to_vec();
        let near = match today.until(date).map(|span| span.get_days()) {
            Ok(0) => Some(t("tasks.due.today")),
            Ok(-1) => Some(t("tasks.due.yesterday")),
            _ => None,
        };
        let title = tf(
            "calendar.panel.title",
            &[
                (
                    "weekday",
                    &t(&format!(
                        "tasks.weekday.{}",
                        date.weekday().to_monday_one_offset()
                    )),
                ),
                ("day", &date.day().to_string()),
                ("month", &month_name(date)),
            ],
        );
        let events: Vec<AnyElement> = items
            .iter()
            .filter_map(|item| match &item.source {
                Source::Event(path) => Some((path.clone(), item)),
                Source::Task(_) => None,
            })
            .map(|(path, item)| {
                let time = match item.start.filter(|_| !item.all_day) {
                    Some(start) => format_time(start, self.hour24).into(),
                    None => t("calendar.all_day"),
                };
                let detail = self.event_detail(&path, item, cx);
                let source = Source::Event(path.clone());
                h_flex()
                    .id(SharedString::from(format!("cal-panel-{path}")))
                    .min_h(zoomed(cx, CAL_PANEL_EVENT))
                    .gap(zoomed(cx, SPACE_2P5))
                    .text_size(zoomed(cx, TEXT_BODY))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.activate(source.clone(), window, cx);
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(zoomed(cx, CAL_PANEL_TIME))
                            .text_color(muted)
                            .child(time),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(item.title.clone()))
                            .children(detail.map(|detail| {
                                div()
                                    .truncate()
                                    .text_size(zoomed(cx, TEXT_CAPTION))
                                    .text_color(muted)
                                    .child(detail)
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        let tasks: Vec<AnyElement> = items
            .iter()
            .filter_map(|item| match &item.source {
                Source::Task(key) => Some((key.clone(), item)),
                Source::Event(_) => None,
            })
            .enumerate()
            .map(|(index, (key, item))| {
                let done = item.kind == (EntryKind::Task { done: true });
                let note = key.path.stem().to_owned();
                let open = Source::Task(key.clone());
                h_flex()
                    .id(("cal-panel-task", index))
                    .min_h(zoomed(cx, CAL_PANEL_TASK))
                    .gap(zoomed(cx, SPACE_2P5))
                    .text_size(zoomed(cx, TEXT_BODY))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_note(open.clone(), window, cx);
                    }))
                    .child(
                        check_box(TASK_CHECKBOX, done, item.overdue, cx)
                            .id(("cal-panel-check", index))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.toggle_task(&key, window, cx);
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(match item.overdue {
                                true => cx.theme().danger,
                                false => foreground,
                            })
                            .when(done, |title| title.line_through().text_color(muted))
                            .child(item.title.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(zoomed(cx, TEXT_CAPTION))
                            .text_color(muted)
                            .child(note),
                    )
                    .into_any_element()
            })
            .collect();
        let info = self.day_info.as_ref().filter(|info| info.date == date);
        // Conferido ao desenhar: ligar e desligar as Diárias não relê o dia.
        let daily = info.filter(|_| is_on(cx, "daily"));
        let note = daily.and_then(|info| info.note.clone()).map(|path| {
            let name = path.stem().to_owned();
            h_flex()
                .id("cal-panel-note")
                .debug_selector(|| "cal-panel-note".to_owned())
                .h(zoomed(cx, 34.))
                .gap(zoomed(cx, SPACE_2))
                .text_size(zoomed(cx, TEXT_BODY))
                .text_color(link)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_note(Source::Event(path.clone()), window, cx);
                }))
                .child(Icon::new(IconName::FileText).size(zoomed(cx, 15.)))
                .child(name)
        });
        let logged = info.filter(|info| info.seconds > 0).map(|info| {
            let count = info.sessions.to_string();
            h_flex()
                .debug_selector(|| "cal-panel-time".to_owned())
                .gap(zoomed(cx, SPACE_2))
                .text_size(zoomed(cx, TEXT_BODY))
                .child(
                    Icon::new(IconName::Timer)
                        .size(zoomed(cx, 15.))
                        .text_color(muted),
                )
                .child(short_duration(info.seconds))
                .child(
                    div()
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(muted)
                        .child(tf("calendar.panel.sessions", &[("count", &count)])),
                )
        });
        let new = outline_button("cal-panel-new", IconName::Plus, t("calendar.panel.new"), cx)
            .w_full()
            .on_click(cx.listener(move |this, _, window, cx| {
                let event = Self::proposal(date);
                this.create(event, window, cx);
            }));
        v_flex()
            .id("cal-day-panel")
            .flex_none()
            .w(zoomed(cx, CAL_PANEL))
            .py(zoomed(cx, SPACE_4))
            .px(zoomed(cx, SPACE_5))
            .border_l_1()
            .border_color(border)
            .bg(background)
            .line_height(relative(CANVAS_LINE_HEIGHT))
            .overflow_y_scroll()
            .child(
                div()
                    .text_size(zoomed(cx, 17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .children(near.map(|near| {
                div()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(muted)
                    .child(near)
            }))
            .when(!events.is_empty(), |panel| {
                panel
                    .child(section("calendar.panel.events", cx))
                    .children(events)
            })
            .when(!tasks.is_empty(), |panel| {
                panel
                    .child(section("calendar.panel.tasks", cx))
                    .children(tasks)
            })
            .when_some(note, |panel, note| {
                panel.child(section("calendar.panel.note", cx)).child(note)
            })
            .when_some(logged, |panel, logged| {
                panel
                    .child(section("calendar.panel.time", cx))
                    .child(logged)
            })
            .child(div().flex_1().min_h(zoomed(cx, SPACE_4)))
            .child(new)
    }
}
