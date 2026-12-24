//! Dados para as visões de mês, semana e dia.

use jiff::ToSpan;
use jiff::civil::{Date, Time, Weekday};

use super::TimeError;
use super::events::{Event, EventKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeekStart {
    #[default]
    Monday,
    Sunday,
}

/// Tarefa com data, como a interface a recebe do vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatedTask {
    pub id: String,
    pub date: Date,
    pub time: Option<Time>,
    pub done: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Event,
    Alarm,
    Task { done: bool },
}

impl EntryKind {
    fn rank(self) -> u8 {
        match self {
            Self::Event => 0,
            Self::Alarm => 1,
            Self::Task { .. } => 2,
        }
    }
}

/// Um item num dia. O título vem de quem chama, pelo `id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub kind: EntryKind,
    /// `None` em dia inteiro, tarefa sem hora ou evento vindo da véspera.
    pub start: Option<Time>,
    /// `None` se não há fim ou se ele é em outro dia.
    pub end: Option<Time>,
    pub all_day: bool,
    pub continues_before: bool,
    pub continues_after: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Day {
    pub date: Date,
    /// Sem hora primeiro; depois por hora, tipo e id.
    pub entries: Vec<Entry>,
}

/// Os sete dias da semana que contém `date`.
pub fn week_days(date: Date, week_start: WeekStart) -> [Date; 7] {
    let first = match week_start {
        WeekStart::Monday => Weekday::Monday,
        WeekStart::Sunday => Weekday::Sunday,
    };
    let back = date.weekday().since(first);
    let mut day = date.checked_sub(i64::from(back).days()).unwrap_or(date);
    std::array::from_fn(|_| {
        let current = day;
        day = day.tomorrow().unwrap_or(day);
        current
    })
}

/// As semanas (de 4 a 6) que cobrem o mês.
pub fn month_grid(
    year: i16,
    month: i8,
    week_start: WeekStart,
) -> Result<Vec<[Date; 7]>, TimeError> {
    let first = Date::new(year, month, 1).map_err(|_| TimeError::OutOfRange)?;
    let last = first.last_of_month();
    let mut weeks = vec![week_days(first, week_start)];
    while let Some(week) = weeks.last()
        && week[6] < last
    {
        let next = week[6].tomorrow().map_err(|_| TimeError::OutOfRange)?;
        weeks.push(week_days(next, week_start));
    }
    Ok(weeks)
}

/// Um [`Day`] para cada data de `from` a `to`, inclusive os vazios: os
/// eventos por hora, depois as tarefas por hora.
/// `events` são pares de id (caminho da nota) e evento.
pub fn day_entries(
    events: &[(String, Event)],
    tasks: &[DatedTask],
    from: Date,
    to: Date,
) -> Vec<Day> {
    let mut days: Vec<Day> = std::iter::successors(Some(from), |d| d.tomorrow().ok())
        .take_while(|d| *d <= to)
        .map(|date| Day {
            date,
            entries: Vec::new(),
        })
        .collect();
    let index = |date: Date| {
        date.duration_since(from)
            .as_hours()
            .try_into()
            .ok()
            .map(|hours: usize| hours / 24)
    };
    for (id, event) in events {
        let kind = match event.kind {
            EventKind::Event => EntryKind::Event,
            EventKind::Alarm => EntryKind::Alarm,
        };
        for occurrence in event.occurrences(from, to) {
            let (first, last) = (occurrence.first_date(), occurrence.last_date());
            let spanned = std::iter::successors(Some(first.max(from)), |d| d.tomorrow().ok())
                .take_while(|d| *d <= last.min(to));
            for date in spanned {
                let Some(day) = index(date).and_then(|i| days.get_mut(i)) else {
                    continue;
                };
                let (before, after) = (date > first, date < last);
                let timed = !occurrence.all_day;
                day.entries.push(Entry {
                    id: id.clone(),
                    kind,
                    start: (timed && !before).then(|| occurrence.start.time()),
                    end: occurrence
                        .end
                        .filter(|_| timed && !after)
                        .map(|end| end.time()),
                    all_day: occurrence.all_day,
                    continues_before: before,
                    continues_after: after,
                });
            }
        }
    }
    for task in tasks.iter().filter(|t| t.date >= from && t.date <= to) {
        if let Some(day) = index(task.date).and_then(|i| days.get_mut(i)) {
            day.entries.push(Entry {
                id: task.id.clone(),
                kind: EntryKind::Task { done: task.done },
                start: task.time,
                end: None,
                all_day: task.time.is_none(),
                continues_before: false,
                continues_after: false,
            });
        }
    }
    for day in &mut days {
        let key = |e: &Entry| {
            (
                matches!(e.kind, EntryKind::Task { .. }),
                e.start,
                e.kind.rank(),
            )
        };
        day.entries
            .sort_by(|a, b| (key(a), &a.id).cmp(&(key(b), &b.id)));
    }
    days
}

#[cfg(test)]
#[path = "calendar_tests.rs"]
mod tests;
