//! Sessões do dia no relatório (P23): a lista com início, fim, duração, tarefa,
//! nota e origem; um painel ao lado corrige uma sessão ou inclui uma manual.
//! Sem vault em disco (avulso) as duas ações ficam desligadas.

use std::fs;
use std::path::Path;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use scriba_core::time::timelog::{Kind, LogFile, Session, add_session, plan_append};
use scriba_core::time::{Stamp, TimeError};

use super::event_dialog::{field_error, invalid_border};
use super::report_view::{ReportView, clip};
use super::{host, short_duration};
use crate::app::zoomed;
use crate::i18n::t;
use crate::theme::metrics::TextCaption as _;

actions!(report, [CloseSessions]);

/// Contexto de teclas da vista: o Esc fecha o painel.
pub(super) const CONTEXT: &str = "Report";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", CloseSessions, Some(CONTEXT))]);
}

/// A vista aberta, para os comandos do registro chegarem a ela.
struct Current(WeakEntity<ReportView>);

impl Global for Current {}

pub(super) fn remember(view: &Entity<ReportView>, cx: &mut App) {
    cx.set_global(Current(view.downgrade()));
}

/// Abre o painel de sessão manual na vista do relatório, no dia de hoje.
pub fn add_in_current(window: &mut Window, cx: &mut App) {
    let Some(view) = cx.try_global::<Current>().and_then(|c| c.0.upgrade()) else {
        return;
    };
    view.update(cx, |view, cx| view.open_add(window, cx));
}

/// Fecha o painel de sessão da vista aberta, se houver.
pub(super) fn close_in_current(cx: &mut App) {
    let Some(view) = cx.try_global::<Current>().and_then(|c| c.0.upgrade()) else {
        return;
    };
    view.update(cx, |view, cx| view.close_editor(cx));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Start,
    End,
}

type Problem = (Field, &'static str);

/// O painel aberto: corrige `target` ou, sem ele, inclui uma sessão manual.
pub(super) struct SessionEditor {
    target: Option<Session>,
    start: Entity<InputState>,
    end: Entity<InputState>,
    error: Option<Problem>,
    _subscriptions: Vec<Subscription>,
}

fn stamp(input: &Entity<InputState>, date: Date, tz: &TimeZone, cx: &App) -> Option<Stamp> {
    let time = Time::strptime("%H:%M", input.read(cx).value().trim()).ok()?;
    let zoned = date.to_datetime(time).to_zoned(tz.clone()).ok()?;
    Some(Stamp::from_zoned(&zoned))
}

fn local_day(stamp: Stamp, tz: &TimeZone) -> Date {
    stamp.timestamp().to_zoned(tz.clone()).date()
}

impl SessionEditor {
    /// Início e fim digitados; as datas são as da sessão (ou o dia mostrado).
    fn resolve(&self, day: Date, tz: &TimeZone, cx: &App) -> Result<(Stamp, Stamp), Problem> {
        let days = self.target.as_ref().map_or((day, day), |session| {
            (local_day(session.start, tz), local_day(session.end, tz))
        });
        let time = "report.session.error.time";
        let start = stamp(&self.start, days.0, tz, cx).ok_or((Field::Start, time))?;
        let end = stamp(&self.end, days.1, tz, cx).ok_or((Field::End, time))?;
        if end.seconds_since(start) <= 0 {
            return Err((Field::End, "report.session.error.order"));
        }
        Ok((start, end))
    }
}

/// Grava a correção trocando só a linha da sessão no arquivo do mês.
fn replace(root: &Path, old: &Session, new: Session) -> Result<(), TimeError> {
    let path = root.join(plan_append(old)?.path);
    let mut log = LogFile::parse(&fs::read_to_string(&path)?);
    log.replace_session(old, new)?;
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, log.to_text())?;
    fs::rename(&temporary, &path)?;
    Ok(())
}

fn write(root: &Path, target: Option<&Session>, start: Stamp, end: Stamp) -> Result<(), TimeError> {
    match target {
        Some(old) => replace(
            root,
            old,
            Session {
                start,
                end,
                ..old.clone()
            },
        ),
        None => add_session(root, &Session::new(start, end)).map(drop),
    }
}

fn failure(error: TimeError) -> Problem {
    match error {
        TimeError::InvalidValue("month") => (Field::Start, "report.session.error.month"),
        other => {
            eprintln!("scriba: sessão não gravada: {other}");
            (Field::End, "report.session.error.save")
        }
    }
}

fn clock(stamp: Stamp, tz: &TimeZone) -> String {
    stamp
        .timestamp()
        .to_zoned(tz.clone())
        .strftime("%H:%M")
        .to_string()
}

fn origin(kind: &Kind) -> SharedString {
    match kind {
        Kind::Manual => t("report.session.kind.manual"),
        Kind::Stopwatch => t("report.session.kind.stopwatch"),
        Kind::Pomodoro => t("report.session.kind.pomodoro"),
        Kind::Other(other) => other.clone().into(),
    }
}

impl ReportView {
    fn can_edit(&self, cx: &App) -> bool {
        self.root(cx).is_some()
    }

    /// As sessões que tocam o dia mostrado, inteiras, em ordem.
    fn day_sessions(&self, tz: &TimeZone) -> Vec<Session> {
        let mut sessions: Vec<Session> = self
            .sessions
            .iter()
            .filter(|session| {
                !clip(std::slice::from_ref(session), self.start, self.start, tz).is_empty()
            })
            .cloned()
            .collect();
        sessions.sort_by_key(|session| session.start.timestamp());
        sessions
    }

    pub fn open_editor(
        &mut self,
        target: Option<Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit(cx) {
            return;
        }
        let tz = host::now(cx).time_zone().clone();
        let input = |window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder("HH:MM"))
        };
        let (start, end) = (input(window, cx), input(window, cx));
        if let Some(session) = &target {
            let (from, to) = (clock(session.start, &tz), clock(session.end, &tz));
            start.update(cx, |input, cx| input.set_value(from, window, cx));
            end.update(cx, |input, cx| input.set_value(to, window, cx));
        }
        start.update(cx, |input, cx| input.focus(window, cx));
        // O "depois" da duração acompanha o que se digita.
        let subscriptions = [&start, &end]
            .map(|input| cx.observe(input, |_, _, cx| cx.notify()))
            .into();
        self.editor = Some(SessionEditor {
            target,
            start,
            end,
            error: None,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    /// Passa ao dia de hoje e abre o painel de sessão manual.
    pub fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_period(scriba_core::time::reports::Period::Day, cx);
        self.open_editor(None, window, cx);
    }

    pub fn close_editor(&mut self, cx: &mut Context<Self>) {
        if self.editor.take().is_some() {
            cx.notify();
        }
    }

    pub fn save_editor(&mut self, cx: &mut Context<Self>) {
        let (Some(root), Some(editor)) = (self.root(cx), &self.editor) else {
            return;
        };
        let tz = host::now(cx).time_zone().clone();
        let saved = editor
            .resolve(self.start, &tz, cx)
            .and_then(|(start, end)| {
                write(&root, editor.target.as_ref(), start, end).map_err(failure)
            });
        match saved {
            Ok(()) => {
                self.editor = None;
                let today = host::today(cx);
                self.services
                    .tracker
                    .update(cx, |tracker, cx| tracker.reload(today, cx));
            }
            Err(problem) => {
                if let Some(editor) = &mut self.editor {
                    editor.error = Some(problem);
                }
            }
        }
        cx.notify();
    }

    /// A lista do dia com o painel ao lado dela.
    pub(super) fn sessions_section(&self, tz: &TimeZone, cx: &Context<Self>) -> AnyElement {
        let enabled = self.can_edit(cx);
        let rows = self.day_sessions(tz);
        let items: Vec<_> = (rows.iter().enumerate())
            .map(|(index, session)| self.session_row(index, session, enabled, tz, cx))
            .collect();
        let list = v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t("report.session.title")),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .debug_selector(|| "report-session-add".to_owned())
                            .child(
                                Button::new("report-session-add")
                                    .xsmall()
                                    .outline()
                                    .label(t("report.session.add"))
                                    .disabled(!enabled)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_editor(None, window, cx)
                                    })),
                            ),
                    ),
            )
            .when(rows.is_empty(), |list| {
                list.child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(t("report.session.none")),
                )
            })
            .children(items);
        h_flex()
            .gap_3()
            .items_start()
            .child(list)
            .when_some(self.editor.as_ref(), |row, editor| {
                row.child(self.editor_panel(editor, tz, cx))
            })
            .into_any_element()
    }

    fn session_row(
        &self,
        index: usize,
        session: &Session,
        enabled: bool,
        tz: &TimeZone,
        cx: &Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let editing = self
            .editor
            .as_ref()
            .and_then(|editor| editor.target.as_ref())
            == Some(session);
        let task = session.task.as_deref().map_or_else(
            || t("report.none.task"),
            |id| {
                self.metadata
                    .get(id)
                    .map_or_else(|| id.to_owned(), |meta| meta.description.clone())
                    .into()
            },
        );
        let note = session.note.as_deref().map_or_else(
            || t("report.none.note"),
            |path| path.trim_end_matches(".md").to_owned().into(),
        );
        let target = session.clone();
        h_flex()
            .debug_selector(move || format!("report-session-{index}"))
            .gap_3()
            .items_center()
            .px_2()
            .py_1()
            .rounded(cx.theme().radius)
            .when(editing, |row| row.bg(cx.theme().muted))
            .child(div().w(zoomed(cx, 96.)).child(format!(
                "{} - {}",
                clock(session.start, tz),
                clock(session.end, tz)
            )))
            .child(
                div()
                    .w(zoomed(cx, 56.))
                    .text_color(muted)
                    .child(short_duration(session.seconds())),
            )
            .child(div().flex_1().min_w_0().truncate().child(task))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(muted)
                    .child(note),
            )
            .child(
                div()
                    .w(zoomed(cx, 80.))
                    .text_caption()
                    .text_color(muted)
                    .child(origin(&session.kind)),
            )
            .child(
                div()
                    .debug_selector(move || format!("report-session-edit-{index}"))
                    .child(
                        Button::new(("report-session-edit", index))
                            .xsmall()
                            .ghost()
                            .label(t("report.session.edit"))
                            .disabled(!enabled)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_editor(Some(target.clone()), window, cx)
                            })),
                    ),
            )
            .into_any_element()
    }

    fn editor_panel(
        &self,
        editor: &SessionEditor,
        tz: &TimeZone,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let after = editor
            .resolve(self.start, tz, cx)
            .ok()
            .map(|(start, end)| end.seconds_since(start));
        let duration = match (&editor.target, after) {
            (Some(old), Some(new)) => format!(
                "{} → {}",
                short_duration(old.seconds()),
                short_duration(new)
            ),
            (Some(old), None) => short_duration(old.seconds()),
            (None, Some(new)) => short_duration(new),
            (None, None) => "-".to_owned(),
        };
        let title = if editor.target.is_some() {
            "report.session.panel.edit"
        } else {
            "report.session.panel.add"
        };
        v_flex()
            .debug_selector(|| "report-session-panel".to_owned())
            .w(zoomed(cx, 240.))
            .flex_shrink_0()
            .border_1()
            .border_color(border)
            .rounded(theme.radius)
            .p_3()
            .gap_2()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(t(title)))
            .child(self.time_field(
                "report.session.start",
                &editor.start,
                Field::Start,
                editor.error,
                cx,
            ))
            .child(self.time_field(
                "report.session.end",
                &editor.end,
                Field::End,
                editor.error,
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child(t("report.session.duration")),
                    )
                    .child(
                        div()
                            .debug_selector(|| "report-session-duration".to_owned())
                            .child(duration),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("report-session-cancel")
                            .xsmall()
                            .ghost()
                            .label(t("tasks.cancel"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_editor(cx))),
                    )
                    .child(
                        div()
                            .debug_selector(|| "report-session-save".to_owned())
                            .child(
                                Button::new("report-session-save")
                                    .xsmall()
                                    .primary()
                                    .label(t("report.session.save"))
                                    .on_click(cx.listener(|this, _, _, cx| this.save_editor(cx))),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn time_field(
        &self,
        label: &str,
        input: &Entity<InputState>,
        field: Field,
        error: Option<Problem>,
        cx: &App,
    ) -> impl IntoElement {
        let error = error
            .filter(|(wrong, _)| *wrong == field)
            .map(|(_, key)| key);
        let (input_id, error_id) = match field {
            Field::Start => ("report-session-start", "report-session-error-start"),
            Field::End => ("report-session-end", "report-session-error-end"),
        };
        v_flex()
            .gap_1()
            .child(div().text_caption().child(t(label)))
            .child(invalid_border(
                div()
                    .debug_selector(|| input_id.to_owned())
                    .child(Input::new(input)),
                error.is_some(),
                cx,
            ))
            .when_some(error, |field, key| {
                field.child(field_error(key, error_id, cx))
            })
    }
}
