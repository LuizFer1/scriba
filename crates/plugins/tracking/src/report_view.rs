//! Relatórios de tempo (D37): totais por dia, semana ou mês, por tarefa, nota
//! e tag, gráfico dos últimos períodos e exportação em CSV. A tela fica em
//! [`render`].

use scriba_plugin_tasks::task_panel::labels::split_tags;
mod chart;
mod render;
pub use render::range_title;
mod tables;

use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::*;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _};
use scriba_features::time::Stamp;
use scriba_features::time::reports::{
    Period, PeriodTotals, TaskMeta, Tasks, period_start, to_csv, totals,
};
use scriba_features::time::timelog::{self, Session, read_range};

use crate::report_sessions::{self, SessionEditor};
use crate::tracking::{self, Tracker};
use scriba_plugin_tasks::task_facts;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::ui::notice::notice;
use scriba_shell::views::host;
use scriba_shell::views::vault_scan::{self, VaultScan};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::panels::{PanelContext, Placement, ViewSpec, register_view};

pub const REPORT_VIEW: &str = "report";

/// A vista, o Esc do painel de sessão e a barra de status.
pub(crate) fn register(cx: &mut Registrar) {
    register_view(
        cx,
        ViewSpec {
            id: REPORT_VIEW,
            title_key: "report.title",
            icon: IconName::ChartColumn,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| {
                let view = cx.new(|cx| ReportView::new(context, window, cx));
                report_sessions::remember(&view, cx);
                view.into()
            },
        },
    );
    report_sessions::bind_keys(cx);
    host::register_view_status(cx, REPORT_VIEW, time_log_status);
}

/// Na barra de status: onde fica o registro de tempo.
fn time_log_status(_: &AnyView, _: &App) -> Option<AnyElement> {
    let folder = timelog::time_dir().to_string_lossy().replace('\\', "/");
    Some(
        div()
            .debug_selector(|| "status-time-log".to_owned())
            .child(tf("status.time_log", &[("path", &folder)]))
            .into_any_element(),
    )
}

pub(crate) fn register_commands(cx: &mut Registrar) {
    register_command(
        cx,
        Command {
            id: "report.open",
            title_key: "report.cmd.open",
            default_keys: &[],
            run: |workspace, window, cx| workspace.open_view(REPORT_VIEW, window, cx),
        },
    );
    register_command(
        cx,
        Command {
            id: "report.session_add",
            title_key: "report.cmd.session_add",
            default_keys: &[],
            run: |workspace, window, cx| {
                workspace.open_view(REPORT_VIEW, window, cx);
                window.defer(cx, report_sessions::add_in_current);
            },
        },
    );
    register_command(
        cx,
        Command {
            id: "report.session_close",
            title_key: "report.cmd.session_close",
            default_keys: &[],
            run: |_, _, cx| report_sessions::close_in_current(cx),
        },
    );
}

pub(super) const PERIODS: [(Period, &str); 3] = [
    (Period::Day, "report.period.day"),
    (Period::Week, "report.period.week"),
    (Period::Month, "report.period.month"),
];

/// Quantos períodos o gráfico mostra, terminando no escolhido.
fn chart_span(period: Period) -> i64 {
    match period {
        Period::Day => 14,
        Period::Week | Period::Month => 12,
    }
}

/// O primeiro dia do período `steps` adiante (ou atrás).
fn shift(period: Period, start: Date, steps: i64) -> Date {
    let span = match period {
        Period::Day => steps.days(),
        Period::Week => steps.weeks(),
        Period::Month => steps.months(),
    };
    start.checked_add(span).unwrap_or(start)
}

pub(super) fn last_day(period: Period, start: Date) -> Date {
    shift(period, start, 1).yesterday().unwrap_or(start)
}

/// As sessões recortadas ao intervalo de dias `[first, last]`.
pub fn clip(sessions: &[Session], first: Date, last: Date, tz: &TimeZone) -> Vec<Session> {
    let midnight = |date: Date| -> Option<Timestamp> {
        date.to_zoned(tz.clone())
            .ok()
            .map(|zoned| zoned.timestamp())
    };
    let (Some(from), Some(to)) = (midnight(first), last.tomorrow().ok().and_then(midnight)) else {
        return Vec::new();
    };
    sessions
        .iter()
        .filter_map(|session| {
            let start = session.start.timestamp();
            let end = session.end.timestamp();
            if end <= from || start >= to {
                return None;
            }
            let mut clipped = session.clone();
            if start < from {
                clipped.start = Stamp::at(from, tz);
            }
            if end > to {
                clipped.end = Stamp::at(to, tz);
            }
            Some(clipped)
        })
        .collect()
}

/// Uma linha de uma das três tabelas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: SharedString,
    pub seconds: i64,
    /// A linha do tempo sem tarefa, nota ou tag, em cinza.
    pub missing: bool,
}

/// Só há o que desenhar se algum período tem tempo; com máximo zero o eixo
/// repetiria "0h" (G3).
pub(super) fn has_data(bars: &[Bar]) -> bool {
    bars.iter().any(|bar| bar.hours > 0.)
}

#[derive(Clone)]
pub(super) struct Bar {
    pub(super) start: Date,
    pub(super) label: SharedString,
    pub(super) hours: f64,
    pub(super) selected: bool,
}

pub struct ReportView {
    scan: Entity<VaultScan>,
    pub(super) tracker: Entity<Tracker>,
    pub(super) workspace: WeakEntity<Workspace>,
    pub(super) period: Period,
    /// Primeiro dia do período escolhido.
    pub(super) start: Date,
    /// Sessões dos períodos mostrados no gráfico.
    pub(super) sessions: Vec<Session>,
    pub(super) metadata: Tasks,
    /// A revisão do registro que está sendo mostrada.
    revision: u64,
    job: Option<Task<()>>,
    /// O painel de correção ou inclusão de sessão (T39).
    pub(super) editor: Option<SessionEditor>,
    /// A barra sob o ponteiro, que mostra o período e o total.
    pub(super) hovered: Option<usize>,
    pub(super) failed: bool,
    _subscriptions: Vec<Subscription>,
}

impl ReportView {
    pub fn new(context: &PanelContext, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let scan = vault_scan::shared(cx);
        let tracker = tracking::shared(cx);
        let subscriptions = vec![
            cx.observe(&scan, |this, _, cx| this.describe(cx)),
            // O relógio de uma sessão não muda o registro; encerrá-la, sim.
            cx.observe(&tracker, |this, tracker, cx| {
                let revision = tracker.read(cx).revision();
                if revision != this.revision {
                    this.revision = revision;
                    this.reload(cx);
                }
            }),
        ];
        let revision = tracker.read(cx).revision();
        let mut view = Self {
            workspace: context.workspace.clone(),
            revision,
            scan,
            tracker,
            period: Period::Week,
            start: period_start(host::today(cx), Period::Week),
            sessions: Vec::new(),
            metadata: Tasks::new(),
            job: None,
            editor: None,
            hovered: None,
            failed: false,
            _subscriptions: subscriptions,
        };
        view.describe(cx);
        view.reload(cx);
        view
    }

    fn describe(&mut self, cx: &mut Context<Self>) {
        self.metadata = task_facts::tasks(self.scan.read(cx))
            .filter_map(|task| {
                Some((
                    task.fields.id.clone()?,
                    TaskMeta {
                        description: task.description.clone(),
                        note: task.path.to_str().map(str::to_owned),
                        tags: task.tags.clone(),
                    },
                ))
            })
            .collect();
        cx.notify();
    }

    pub(super) fn root(&self, cx: &App) -> Option<PathBuf> {
        self.tracker.read(cx).root().map(std::path::Path::to_owned)
    }

    /// Relê o registro, fora da thread da interface.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root(cx) else {
            self.sessions.clear();
            cx.notify();
            return;
        };
        let first = shift(self.period, self.start, 1 - chart_span(self.period));
        let last = last_day(self.period, self.start);
        let work = cx.background_spawn(async move { read_range(&root, first, last) });
        self.job = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                this.failed = result.is_err();
                this.sessions = result.unwrap_or_else(|error| {
                    eprintln!("scriba: relatório: {error}");
                    Vec::new()
                });
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn set_period(&mut self, period: Period, cx: &mut Context<Self>) {
        self.editor = None;
        self.hovered = None;
        self.period = period;
        self.start = period_start(host::today(cx), period);
        self.reload(cx);
        cx.notify();
    }

    pub fn step(&mut self, steps: i64, cx: &mut Context<Self>) {
        self.editor = None;
        self.hovered = None;
        self.start = shift(self.period, self.start, steps);
        self.reload(cx);
        cx.notify();
    }

    fn selected_sessions(&self, tz: &TimeZone) -> Vec<Session> {
        clip(
            &self.sessions,
            self.start,
            last_day(self.period, self.start),
            tz,
        )
    }

    fn selected_totals(&self, tz: &TimeZone) -> Option<PeriodTotals> {
        totals(&self.selected_sessions(tz), &self.metadata, self.period, tz)
            .into_iter()
            .find(|total| total.start == self.start)
    }

    fn entries(
        map: &BTreeMap<Option<String>, i64>,
        name: impl Fn(&str) -> SharedString,
        missing: &str,
    ) -> Vec<Entry> {
        let mut entries: Vec<Entry> = map
            .iter()
            .map(|(key, seconds)| Entry {
                name: key.as_deref().map_or_else(|| t(missing), &name),
                seconds: *seconds,
                missing: key.is_none(),
            })
            .collect();
        entries.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.name.cmp(&b.name)));
        entries
    }

    /// Total do período e as tabelas por tarefa, nota e tag.
    pub fn summary(&self, cx: &App) -> (i64, [Vec<Entry>; 3]) {
        let tz = host::now(cx).time_zone().clone();
        let Some(total) = self.selected_totals(&tz) else {
            return Default::default();
        };
        // Sem as tags, como no canvas.
        let task = |id: &str| -> SharedString {
            self.metadata
                .get(id)
                .map_or_else(
                    || id.to_owned(),
                    |meta| split_tags(&meta.description, &meta.tags).0,
                )
                .into()
        };
        // Só o nome da nota, como no canvas; a pasta fica no CSV.
        let note = |path: &str| -> SharedString {
            let name = path.rsplit('/').next().unwrap_or(path);
            name.trim_end_matches(".md").to_owned().into()
        };
        let tag = |tag: &str| -> SharedString { format!("#{tag}").into() };
        (
            total.seconds,
            [
                Self::entries(&total.by_task, task, "report.none.task"),
                Self::entries(&total.by_note, note, "report.none.note"),
                Self::entries(&total.by_tag, tag, "report.none.tag"),
            ],
        )
    }

    /// Os dias do período escolhido, com o tempo de cada um.
    pub(super) fn days(&self, tz: &TimeZone) -> Vec<(Date, i64)> {
        let all = totals(&self.selected_sessions(tz), &self.metadata, Period::Day, tz);
        let last = last_day(self.period, self.start);
        std::iter::successors(Some(self.start), |day| day.tomorrow().ok())
            .take_while(|day| *day <= last)
            .map(|day| {
                let seconds = all.iter().find(|total| total.start == day);
                (day, seconds.map_or(0, |total| total.seconds))
            })
            .collect()
    }

    /// Volta ao período que contém hoje.
    pub fn current(&mut self, cx: &mut Context<Self>) {
        self.set_period(self.period, cx);
    }

    /// Vai ao período que começa em `start`.
    pub(super) fn jump(&mut self, start: Date, cx: &mut Context<Self>) {
        self.editor = None;
        self.hovered = None;
        self.start = start;
        self.reload(cx);
        cx.notify();
    }

    pub(super) fn bars(&self, tz: &TimeZone) -> Vec<Bar> {
        let all = totals(&self.sessions, &self.metadata, self.period, tz);
        (1 - chart_span(self.period)..=0)
            .map(|step| {
                let start = shift(self.period, self.start, step);
                let seconds = all
                    .iter()
                    .find(|total| total.start == start)
                    .map_or(0, |total| total.seconds);
                let label = match self.period {
                    Period::Month => start.strftime("%m/%y").to_string(),
                    Period::Day | Period::Week => start.strftime("%d/%m").to_string(),
                };
                Bar {
                    start,
                    label: label.into(),
                    hours: seconds as f64 / 3600.,
                    selected: step == 0,
                }
            })
            .collect()
    }

    pub fn csv(&self, cx: &App) -> String {
        let tz = host::now(cx).time_zone().clone();
        to_csv(&self.selected_sessions(&tz), &self.metadata, &tz)
    }

    /// Pergunta onde gravar o CSV do período.
    pub fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root(cx) else {
            return;
        };
        let content = self.csv(cx);
        let name = format!("tempo-{}.csv", self.start);
        let chosen = cx.prompt_for_new_path(&root, Some(&name));
        cx.spawn_in(window, async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let saved = std::fs::write(&path, content);
            cx.update(|window, cx| match saved {
                Ok(()) => notice(window, cx, "report.exported"),
                Err(error) => {
                    eprintln!("scriba: CSV não gravado: {error}");
                    notice(window, cx, "report.export_failed");
                }
            })
            .ok();
        })
        .detach();
    }
}
