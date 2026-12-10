//! Relatórios de tempo (D37): totais por dia, semana ou mês, por tarefa, nota
//! e tag, gráfico dos últimos períodos e exportação em CSV.

use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::BarChart;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _};
use scriba_core::time::Stamp;
use scriba_core::time::reports::{
    Period, PeriodTotals, TaskMeta, Tasks, period_start, to_csv, totals,
};
use scriba_core::time::timelog::{Session, read_range};

use super::{Services, host, notice, short_duration};
use crate::i18n::{t, tf};
use crate::workspace::panels::PanelContext;

const PERIODS: [(Period, &str); 3] = [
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

fn last_day(period: Period, start: Date) -> Date {
    shift(period, start, 1).yesterday().unwrap_or(start)
}

/// As sessões recortadas ao intervalo de dias `[first, last]`.
fn clip(sessions: &[Session], first: Date, last: Date, tz: &TimeZone) -> Vec<Session> {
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
}

#[derive(Clone)]
struct Bar {
    label: SharedString,
    hours: f64,
    selected: bool,
}

pub struct ReportView {
    services: Services,
    period: Period,
    /// Primeiro dia do período escolhido.
    start: Date,
    /// Sessões dos períodos mostrados no gráfico.
    sessions: Vec<Session>,
    metadata: Tasks,
    /// A revisão do registro que está sendo mostrada.
    revision: u64,
    job: Option<Task<()>>,
    failed: bool,
    _subscriptions: Vec<Subscription>,
}

impl ReportView {
    pub fn new(_: &PanelContext, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let services = cx.global::<Services>().clone();
        let subscriptions = vec![
            cx.observe(&services.scan, |this, _, cx| this.describe(cx)),
            // O relógio de uma sessão não muda o registro; encerrá-la, sim.
            cx.observe(&services.tracker, |this, tracker, cx| {
                let revision = tracker.read(cx).revision();
                if revision != this.revision {
                    this.revision = revision;
                    this.reload(cx);
                }
            }),
        ];
        let revision = services.tracker.read(cx).revision();
        let mut view = Self {
            revision,
            services,
            period: Period::Week,
            start: period_start(host::today(cx), Period::Week),
            sessions: Vec::new(),
            metadata: Tasks::new(),
            job: None,
            failed: false,
            _subscriptions: subscriptions,
        };
        view.describe(cx);
        view.reload(cx);
        view
    }

    fn describe(&mut self, cx: &mut Context<Self>) {
        self.metadata = self
            .services
            .scan
            .read(cx)
            .tasks()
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

    fn root(&self, cx: &App) -> Option<PathBuf> {
        self.services
            .tracker
            .read(cx)
            .root()
            .map(std::path::Path::to_owned)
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
        self.period = period;
        self.start = period_start(host::today(cx), period);
        self.reload(cx);
        cx.notify();
    }

    pub fn step(&mut self, steps: i64, cx: &mut Context<Self>) {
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
        let task = |id: &str| -> SharedString {
            self.metadata
                .get(id)
                .map_or_else(|| id.to_owned(), |meta| meta.description.clone())
                .into()
        };
        let note = |path: &str| -> SharedString { path.trim_end_matches(".md").to_owned().into() };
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

    fn bars(&self, tz: &TimeZone) -> Vec<Bar> {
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

    fn table(&self, title: &str, entries: &[Entry], cx: &App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .flex_1()
            .min_w(px(200.))
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .p_2()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(t(title)),
            )
            .children(entries.iter().map(|entry| {
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(div().min_w_0().truncate().child(entry.name.clone()))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(muted)
                            .child(short_duration(entry.seconds)),
                    )
            }))
    }
}

impl Render for ReportView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tz = host::now(cx).time_zone().clone();
        let status = host::render_status_items(window, cx);
        let (seconds, [by_task, by_note, by_tag]) = self.summary(cx);
        let bars = self.bars(&tz);
        let periods = PERIODS
            .iter()
            .enumerate()
            .map(|(index, (period, key))| {
                let period = *period;
                Button::new(("period", index))
                    .xsmall()
                    .ghost()
                    .label(t(key))
                    .selected(self.period == period)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_period(period, cx)))
            })
            .collect::<Vec<_>>();
        let range: SharedString = match self.period {
            Period::Day => self.start.to_string().into(),
            Period::Week => tf(
                "report.range",
                &[
                    ("from", &self.start.to_string()),
                    ("to", &last_day(self.period, self.start).to_string()),
                ],
            ),
            Period::Month => self.start.strftime("%Y-%m").to_string().into(),
        };
        let selected_color = cx.theme().primary;
        let other_color = cx.theme().primary.opacity(0.45);
        let empty = seconds == 0;
        v_flex()
            .id("report")
            .size_full()
            .overflow_y_scroll()
            .text_sm()
            .p_3()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t("report.title")),
                    )
                    .child(div().flex_1())
                    .children(status),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .items_center()
                    .children(periods)
                    .child(
                        Button::new("report-previous")
                            .xsmall()
                            .ghost()
                            .icon(IconName::ChevronLeft)
                            .tooltip(t("report.previous"))
                            .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
                    )
                    .child(div().child(range))
                    .child(
                        Button::new("report-next")
                            .xsmall()
                            .ghost()
                            .icon(IconName::ChevronRight)
                            .tooltip(t("report.next"))
                            .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                    )
                    .child(div().flex_1())
                    .child(
                        div().debug_selector(|| "report-export".to_owned()).child(
                            Button::new("report-export")
                                .xsmall()
                                .outline()
                                .icon(IconName::Download)
                                .label(t("report.export"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.export(window, cx)),
                                ),
                        ),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_end()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(short_duration(seconds)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .pb_1()
                            .text_color(cx.theme().muted_foreground)
                            .child(t("report.total")),
                    ),
            )
            .child(
                div().h(px(180.)).w_full().child(
                    BarChart::new(bars)
                        .band(|bar: &Bar| bar.label.clone())
                        .value(|bar: &Bar| bar.hours)
                        .fill(move |bar: &Bar, _, _, _| {
                            if bar.selected {
                                selected_color
                            } else {
                                other_color
                            }
                        })
                        .name(t("report.hours"))
                        .value_axis(true)
                        .value_tick_format(|hours| format!("{hours:.0}h"))
                        .tooltip_value(|bar: &Bar, _| {
                            short_duration((bar.hours * 3600.).round() as i64).into()
                        }),
                ),
            )
            .when(self.failed, |view| {
                view.child(
                    div()
                        .text_color(cx.theme().danger)
                        .child(t("time.error.file")),
                )
            })
            .when(empty && !self.failed, |view| {
                view.child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(t("report.empty")),
                )
            })
            .when(!empty, |view| {
                view.child(
                    h_flex()
                        .gap_3()
                        .flex_wrap()
                        .items_start()
                        .child(self.table("report.by_task", &by_task, cx))
                        .child(self.table("report.by_note", &by_note, cx))
                        .child(self.table("report.by_tag", &by_tag, cx)),
                )
            })
    }
}
