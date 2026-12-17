//! Relatórios de tempo (D37) e o resumo do dashboard (D47).
//!
//! Tudo é calculado no fuso recebido, com as sessões divididas à meia-noite.
//! Para incluir a sessão ainda aberta, passe também
//! [`RunningSession::close`](super::timelog::RunningSession::close) de agora.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use jiff::Zoned;
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

use super::Stamp;
use super::timelog::{DaySlice, Kind, Session, split_by_day};

/// O que o relatório precisa saber de uma tarefa.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskMeta {
    pub description: String,
    pub note: Option<String>,
    pub tags: Vec<String>,
}

/// Metadados por id de tarefa.
pub type Tasks = HashMap<String, TaskMeta>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Day,
    /// Começa na segunda-feira.
    Week,
    Month,
}

/// Totais, em segundos, de um período. `None` agrupa o que não tem tarefa,
/// nota ou tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeriodTotals {
    /// Primeiro dia do período.
    pub start: Date,
    pub seconds: i64,
    pub by_task: BTreeMap<Option<String>, i64>,
    pub by_note: BTreeMap<Option<String>, i64>,
    /// Uma sessão conta inteira em cada tag da tarefa, então a soma pode
    /// passar de `seconds`.
    pub by_tag: BTreeMap<Option<String>, i64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dashboard {
    pub today_seconds: i64,
    pub week_seconds: i64,
    pub pomodoros_today: u32,
}

/// Primeiro dia do período que contém `date`.
pub fn period_start(date: Date, period: Period) -> Date {
    match period {
        Period::Day => date,
        Period::Week => {
            let back = date.weekday().since(Weekday::Monday);
            date.checked_sub(i64::from(back).days()).unwrap_or(date)
        }
        Period::Month => date.first_of_month(),
    }
}

/// A nota da tarefa ou, sem ela, a gravada na sessão.
fn note_of<'a>(session: &'a Session, task: Option<&'a TaskMeta>) -> Option<&'a str> {
    task.and_then(|t| t.note.as_deref())
        .or(session.note.as_deref())
}

fn meta<'a>(session: &Session, tasks: &'a Tasks) -> Option<&'a TaskMeta> {
    session.task.as_ref().and_then(|id| tasks.get(id))
}

/// Só os períodos com tempo, em ordem.
pub fn totals(
    sessions: &[Session],
    tasks: &Tasks,
    period: Period,
    tz: &TimeZone,
) -> Vec<PeriodTotals> {
    let mut periods: BTreeMap<Date, PeriodTotals> = BTreeMap::new();
    for session in sessions {
        let task = meta(session, tasks);
        let note = note_of(session, task).map(String::from);
        let tags: BTreeSet<&String> = task.map(|t| t.tags.iter().collect()).unwrap_or_default();
        for slice in split_by_day(session, tz) {
            let start = period_start(slice.date, period);
            let seconds = slice.seconds();
            let total = periods.entry(start).or_insert_with(|| PeriodTotals {
                start,
                ..PeriodTotals::default()
            });
            total.seconds += seconds;
            *total.by_task.entry(session.task.clone()).or_default() += seconds;
            *total.by_note.entry(note.clone()).or_default() += seconds;
            if tags.is_empty() {
                *total.by_tag.entry(None).or_default() += seconds;
            }
            for &tag in &tags {
                *total.by_tag.entry(Some(tag.clone())).or_default() += seconds;
            }
        }
    }
    periods.into_values().collect()
}

struct Row<'a> {
    slice: DaySlice,
    session: &'a Session,
    /// Só o último trecho de um pomodoro dividido conta como completo.
    completed: Option<bool>,
}

fn field(value: &str) -> String {
    if value.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn local(at: Timestamp, tz: &TimeZone) -> String {
    Stamp::at(at, tz).to_string()
}

/// CSV (RFC 4180, CRLF) com uma linha por sessão e por dia, em ordem de
/// início. Sem BOM: acrescente um se o destino for o Excel.
pub fn to_csv(sessions: &[Session], tasks: &Tasks, tz: &TimeZone) -> String {
    let mut rows = Vec::new();
    for session in sessions {
        let slices = split_by_day(session, tz);
        let last = slices.len().saturating_sub(1);
        rows.extend(slices.into_iter().enumerate().map(|(index, slice)| Row {
            slice,
            session,
            completed: session.completed.map(|done| done && index == last),
        }));
    }
    rows.sort_by(|a, b| {
        (a.slice.start, a.slice.end, &a.session.task).cmp(&(
            b.slice.start,
            b.slice.end,
            &b.session.task,
        ))
    });

    let mut csv =
        "date,start,end,duration_seconds,task_id,task,note,tags,kind,completed\r\n".to_owned();
    for row in rows {
        let task = meta(row.session, tasks);
        let columns = [
            row.slice.date.strftime("%Y-%m-%d").to_string(),
            local(row.slice.start, tz),
            local(row.slice.end, tz),
            row.slice.seconds().to_string(),
            row.session.task.clone().unwrap_or_default(),
            task.map(|t| t.description.clone()).unwrap_or_default(),
            note_of(row.session, task).unwrap_or_default().to_owned(),
            task.map(|t| {
                let mut seen = BTreeSet::new();
                let tags: Vec<&str> = t
                    .tags
                    .iter()
                    .map(String::as_str)
                    .filter(|tag| seen.insert(*tag))
                    .collect();
                tags.join(" ")
            })
            .unwrap_or_default(),
            row.session.kind.as_str().to_owned(),
            row.completed.map(|c| c.to_string()).unwrap_or_default(),
        ];
        let line: Vec<String> = columns.iter().map(|c| field(c)).collect();
        csv.push_str(&line.join(","));
        csv.push_str("\r\n");
    }
    csv
}

/// Hoje, semana atual e pomodoros completados hoje, no fuso de `now`.
pub fn dashboard(sessions: &[Session], now: &Zoned) -> Dashboard {
    let tz = now.time_zone();
    let today = now.date();
    let week = period_start(today, Period::Week);
    let mut dashboard = Dashboard::default();
    for session in sessions {
        for slice in split_by_day(session, tz) {
            if slice.date == today {
                dashboard.today_seconds += slice.seconds();
            }
            if period_start(slice.date, Period::Week) == week {
                dashboard.week_seconds += slice.seconds();
            }
        }
        if session.kind == Kind::Pomodoro
            && session.completed == Some(true)
            && session.end.timestamp().to_zoned(tz.clone()).date() == today
        {
            dashboard.pomodoros_today += 1;
        }
    }
    dashboard
}

#[cfg(test)]
#[path = "reports_tests.rs"]
mod tests;
