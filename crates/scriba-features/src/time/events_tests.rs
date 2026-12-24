use jiff::civil::{Date, DateTime, date};
use jiff::tz::TimeZone;

use super::*;
use crate::time::TimeError;

fn dt(y: i16, m: i8, d: i8, h: i8, min: i8) -> DateTime {
    date(y, m, d).at(h, min, 0, 0)
}

fn timed(start: DateTime, repeat: &str) -> Event {
    let mut event = Event::new(When::DateTime(start));
    event.repeat = (!repeat.is_empty()).then(|| Repeat::parse(repeat).unwrap());
    event
}

fn dates(event: &Event, from: Date, to: Date) -> Vec<Date> {
    event
        .occurrences(from, to)
        .iter()
        .map(|o| o.start.date())
        .collect()
}

#[test]
fn repeat_syntax_round_trips() {
    for text in [
        "every day",
        "every 3 days",
        "every week",
        "every 2 weeks until 2027-03-01",
        "every month",
        "every 5 years",
    ] {
        assert_eq!(Repeat::parse(text).unwrap().to_string(), text);
    }
    assert_eq!(Repeat::parse("Weekly").unwrap().to_string(), "every week");
    assert_eq!(
        Repeat::parse("every 1 month until 2027-01-31")
            .unwrap()
            .to_string(),
        "every month until 2027-01-31"
    );
    for text in [
        "",
        "every",
        "every 0 days",
        "every x days",
        "every day until",
        "every day until amanhã",
        "every other week",
        "every 100000 days",
    ] {
        assert_eq!(Repeat::parse(text), None, "{text}");
    }
}

#[test]
fn reads_a_full_event_note() {
    let text = "---\ntype: event\nstart: 2026-12-09T10:00\nend: 2026-12-09 11:30:00\nrepeat: every week\nreminder: [10, 60]\nlocation: \"Sala: 2\"\nautor: eu\n---\ncorpo";
    let e = Event::from_note(text).unwrap().unwrap();
    assert_eq!(e.kind, EventKind::Event);
    assert_eq!(e.start, When::DateTime(dt(2026, 12, 9, 10, 0)));
    assert_eq!(e.end, Some(When::DateTime(dt(2026, 12, 9, 11, 30))));
    assert_eq!(
        (e.all_day, e.reminders.clone(), e.location.as_deref()),
        (false, vec![10, 60], Some("Sala: 2"))
    );
    // aplicar o mesmo evento não toca o arquivo
    assert_eq!(e.apply_to(text), text);
}

#[test]
fn applying_a_change_rewrites_only_that_key() {
    let text = "---\r\n# c\r\ntype: Event\r\nstart: 2026-12-09 10:00\r\nreminder: 10\r\nautor: eu\r\n---\r\ncorpo\r\n";
    let mut e = Event::from_note(text).unwrap().unwrap();
    e.reminders = vec![15];
    assert_eq!(
        e.apply_to(text),
        text.replace("reminder: 10", "reminder: 15")
    );
    e.reminders.clear();
    assert_eq!(e.apply_to(text), text.replace("reminder: 10\r\n", ""));
}

#[test]
fn format_round_trips() {
    let mut full = timed(dt(2026, 12, 9, 10, 0), "every 2 months until 2028-01-01");
    full.end = Some(When::DateTime(
        dt(2026, 12, 9, 10, 0).date().at(11, 0, 30, 0),
    ));
    full.reminders = vec![0, 1440];
    full.location = Some("Praça da Sé, 1 #2".into());
    let mut all_day = Event::new(When::Date(date(2026, 12, 24)));
    all_day.all_day = true;
    all_day.end = Some(When::Date(date(2026, 12, 26)));
    let mut alarm = Event::new(When::DateTime(dt(2026, 12, 9, 7, 0)));
    alarm.kind = EventKind::Alarm;
    alarm.reminders = vec![5];
    for event in [full, all_day, alarm] {
        let note = event.apply_to("corpo\n");
        assert!(note.ends_with("---\ncorpo\n"), "{note}");
        assert_eq!(Event::from_note(&note).unwrap(), Some(event), "{note}");
    }
}

#[test]
fn notes_that_are_not_events_and_broken_events() {
    for text in [
        "",
        "# x",
        "---\ntype: pessoa\n---\n",
        "---\nstart: 2026-01-01\n---\n",
    ] {
        assert_eq!(Event::from_note(text).unwrap(), None);
    }
    let broken = [
        ("", "start"),
        ("start: amanhã\n", "start"),
        ("start: 2026-12-09T10:00-03:00\n", "start"),
        ("start: 2026-02-30\n", "start"),
        ("start: 2026-12-09T10:00\nend: 2026-12-09T09:00\n", "end"),
        ("start: 2026-12-09\nallDay: talvez\n", "allDay"),
        ("start: 2026-12-09\nrepeat: às vezes\n", "repeat"),
        ("start: 2026-12-09\nreminder: [10, x]\n", "reminder"),
    ];
    for (keys, expected) in broken {
        let text = format!("---\ntype: event\n{keys}---\n");
        match Event::from_note(&text) {
            Err(TimeError::InvalidValue(k) | TimeError::MissingKey(k)) => {
                assert_eq!(k, expected, "{keys}")
            }
            other => panic!("{keys}: {other:?}"),
        }
    }
}

#[test]
fn monthly_on_31st_clamps_without_drifting() {
    let e = timed(dt(2024, 1, 31, 9, 0), "every month");
    assert_eq!(
        dates(&e, date(2024, 1, 1), date(2024, 5, 31)),
        vec![
            date(2024, 1, 31),
            date(2024, 2, 29),
            date(2024, 3, 31),
            date(2024, 4, 30),
            date(2024, 5, 31)
        ]
    );
}

#[test]
fn yearly_on_feb_29() {
    let e = timed(dt(2024, 2, 29, 9, 0), "every year");
    assert_eq!(
        dates(&e, date(2025, 1, 1), date(2028, 12, 31)),
        vec![
            date(2025, 2, 28),
            date(2026, 2, 28),
            date(2027, 2, 28),
            date(2028, 2, 29)
        ]
    );
}

#[test]
fn interval_until_and_far_ranges() {
    let e = timed(dt(2026, 12, 7, 9, 0), "every 2 weeks until 2027-01-04");
    assert_eq!(
        dates(&e, date(2026, 1, 1), date(2030, 1, 1)),
        vec![date(2026, 12, 7), date(2026, 12, 21), date(2027, 1, 4)]
    );
    assert_eq!(dates(&e, date(2027, 1, 5), date(2030, 1, 1)), vec![]);
    let daily = timed(dt(2000, 1, 1, 9, 0), "every 3 days");
    assert_eq!(
        dates(&daily, date(2026, 12, 1), date(2026, 12, 7)),
        vec![date(2026, 12, 1), date(2026, 12, 4), date(2026, 12, 7)]
    );
    // antes do início não há nada
    assert!(dates(&daily, date(1999, 1, 1), date(1999, 12, 31)).is_empty());
    assert_eq!(
        dates(
            &timed(dt(2026, 5, 5, 1, 0), ""),
            date(2026, 5, 5),
            date(2026, 5, 5)
        ),
        vec![date(2026, 5, 5)]
    );
}

#[test]
fn overlapping_occurrences_are_included() {
    let mut e = timed(dt(2026, 12, 1, 23, 0), "every week");
    e.end = Some(When::DateTime(dt(2026, 12, 2, 1, 0)));
    assert_eq!(
        dates(&e, date(2026, 12, 9), date(2026, 12, 9)),
        vec![date(2026, 12, 8)]
    );
    // terminar à meia-noite não ocupa o dia seguinte
    e.end = Some(When::DateTime(dt(2026, 12, 2, 0, 0)));
    assert!(dates(&e, date(2026, 12, 9), date(2026, 12, 9)).is_empty());

    let mut trip = Event::new(When::Date(date(2026, 1, 30)));
    trip.end = Some(When::Date(date(2026, 2, 2)));
    trip.repeat = Repeat::parse("every month");
    let found = trip.occurrences(date(2026, 3, 1), date(2026, 3, 1));
    assert_eq!(found.len(), 1);
    assert_eq!(
        (
            found[0].first_date(),
            found[0].last_date(),
            found[0].all_day
        ),
        (date(2026, 2, 28), date(2026, 3, 3), true)
    );
}

#[test]
fn wall_clock_time_survives_dst() {
    let ny = TimeZone::get("America/New_York").unwrap();
    let starts = |e: &Event, from: Date, to: Date| -> Vec<String> {
        e.occurrences(from, to)
            .iter()
            .map(|o| o.start_in(&ny).unwrap().strftime("%H:%M %:z").to_string())
            .collect()
    };
    let nine = timed(dt(2026, 3, 7, 9, 0), "every day");
    assert_eq!(
        starts(&nine, date(2026, 3, 7), date(2026, 3, 9)),
        ["09:00 -05:00", "09:00 -04:00", "09:00 -04:00"]
    );
    // 02:30 não existe em 08/03: vira 03:30
    let gap = timed(dt(2026, 3, 8, 2, 30), "");
    assert_eq!(
        starts(&gap, date(2026, 3, 8), date(2026, 3, 8)),
        ["03:30 -04:00"]
    );
    // 01:30 acontece duas vezes em 01/11: vale a primeira
    let fold = timed(dt(2026, 11, 1, 1, 30), "");
    assert_eq!(
        starts(&fold, date(2026, 11, 1), date(2026, 11, 1)),
        ["01:30 -04:00"]
    );
}

#[test]
fn end_never_resolves_before_start() {
    let ny = TimeZone::get("America/New_York").unwrap();
    let mut e = timed(dt(2026, 3, 8, 2, 30), "");
    e.end = Some(When::DateTime(dt(2026, 3, 8, 3, 0)));
    let o = e.occurrences(date(2026, 3, 8), date(2026, 3, 8))[0];
    assert!(o.end_in(&ny).unwrap().unwrap() >= o.start_in(&ny).unwrap());
}
