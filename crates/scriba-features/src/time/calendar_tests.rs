use jiff::civil::{date, time};

use super::*;
use crate::time::TimeError;
use crate::time::events::{Event, EventKind, Repeat};
use scriba_core::dates::When;

#[test]
fn month_grid_has_only_the_needed_weeks() {
    let grid = |y, m, start| month_grid(y, m, start).unwrap();
    // fevereiro de 2027 começa na segunda: quatro semanas exatas
    let feb = grid(2027, 2, WeekStart::Monday);
    assert_eq!(
        (feb.len(), feb[0][0], feb[3][6]),
        (4, date(2027, 2, 1), date(2027, 2, 28))
    );
    let dec = grid(2026, 12, WeekStart::Monday);
    assert_eq!(
        (dec.len(), dec[0][0], dec[4][6]),
        (5, date(2026, 11, 30), date(2027, 1, 3))
    );
    let sunday = grid(2026, 12, WeekStart::Sunday);
    assert_eq!(
        (sunday[0][0], sunday[4][6]),
        (date(2026, 11, 29), date(2027, 1, 2))
    );
    assert_eq!(grid(2026, 8, WeekStart::Monday).len(), 6);
    assert!(matches!(
        month_grid(2026, 13, WeekStart::Monday),
        Err(TimeError::OutOfRange)
    ));
}

#[test]
fn week_days_around_a_date() {
    let week = week_days(date(2026, 12, 9), WeekStart::Monday);
    assert_eq!((week[0], week[6]), (date(2026, 12, 7), date(2026, 12, 13)));
    assert_eq!(
        week_days(date(2026, 12, 13), WeekStart::Sunday)[0],
        date(2026, 12, 13)
    );
}

#[test]
fn lists_events_before_tasks_each_sorted_by_time() {
    let timed = |h: i8| When::DateTime(date(2026, 12, 7).at(h, 0, 0, 0));
    let mut weekly = Event::new(timed(14));
    weekly.repeat = Repeat::parse("every week");
    weekly.end = Some(timed(15));
    let mut alarm = Event::new(timed(7));
    alarm.kind = EventKind::Alarm;
    let mut trip = Event::new(When::Date(date(2026, 12, 13)));
    trip.end = Some(When::Date(date(2026, 12, 15)));
    let events = [
        ("weekly.md".to_owned(), weekly),
        ("alarm.md".to_owned(), alarm),
        ("trip.md".to_owned(), trip),
    ];
    let task = |id: &str, day: i8, at: Option<i8>, done: bool| DatedTask {
        id: id.into(),
        date: date(2026, 12, day),
        time: at.map(|h| time(h, 0, 0, 0)),
        done,
    };
    let tasks = [
        task("b", 14, Some(14), false),
        task("a", 14, None, true),
        task("fora", 20, None, false),
    ];

    let days = day_entries(&events, &tasks, date(2026, 12, 14), date(2026, 12, 16));
    assert_eq!(
        days.iter().map(|d| d.date).collect::<Vec<_>>(),
        vec![date(2026, 12, 14), date(2026, 12, 15), date(2026, 12, 16)]
    );
    let ids = |i: usize| {
        days[i]
            .entries
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(0), ["trip.md", "weekly.md", "a", "b"]);
    assert_eq!(ids(1), ["trip.md"]);
    assert!(days[2].entries.is_empty());

    let trip = &days[0].entries[0];
    assert_eq!(
        (trip.all_day, trip.continues_before, trip.continues_after),
        (true, true, true)
    );
    assert_eq!(days[0].entries[2].kind, EntryKind::Task { done: true });
    let weekly = &days[0].entries[1];
    assert_eq!(
        (weekly.kind, weekly.start, weekly.end),
        (
            EntryKind::Event,
            Some(time(14, 0, 0, 0)),
            Some(time(15, 0, 0, 0))
        )
    );

    let first = day_entries(&events, &[], date(2026, 12, 7), date(2026, 12, 7));
    assert_eq!(first[0].entries[0].kind, EntryKind::Alarm);
}

#[test]
fn timed_event_across_days_shows_start_and_end_on_each_side() {
    let mut night = Event::new(When::DateTime(date(2026, 12, 9).at(22, 0, 0, 0)));
    night.end = Some(When::DateTime(date(2026, 12, 10).at(2, 0, 0, 0)));
    let days = day_entries(
        &[("n".to_owned(), night)],
        &[],
        date(2026, 12, 9),
        date(2026, 12, 10),
    );
    let (a, b) = (&days[0].entries[0], &days[1].entries[0]);
    assert_eq!(
        (a.start, a.end, a.continues_after),
        (Some(time(22, 0, 0, 0)), None, true)
    );
    assert_eq!(
        (b.start, b.end, b.continues_before),
        (None, Some(time(2, 0, 0, 0)), true)
    );
    assert!(day_entries(&[], &[], date(2026, 12, 10), date(2026, 12, 9)).is_empty());
}
