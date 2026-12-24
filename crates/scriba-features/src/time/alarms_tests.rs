use jiff::civil::{DateTime, date};
use jiff::tz::TimeZone;
use jiff::{Span, Zoned};

use super::*;
use crate::time::TimeError;
use crate::time::events::{Event, EventKind, Repeat};
use scriba_core::dates::When;

fn tz() -> TimeZone {
    TimeZone::get("America/Sao_Paulo").unwrap()
}

fn civil(day: i8, h: i8, m: i8) -> DateTime {
    date(2026, 12, day).at(h, m, 0, 0)
}

fn now(day: i8, h: i8, m: i8) -> Zoned {
    civil(day, h, m).to_zoned(tz()).unwrap()
}

fn plus(base: &Zoned, seconds: i64) -> Zoned {
    base.checked_add(Span::new().seconds(seconds)).unwrap()
}

fn alarm(id: &str, start: DateTime, repeat: &str) -> Source {
    let mut event = Event::new(When::DateTime(start));
    event.kind = EventKind::Alarm;
    event.repeat = (!repeat.is_empty()).then(|| Repeat::parse(repeat).unwrap());
    Source::Event {
        id: id.into(),
        event,
    }
}

fn fired(check: &Check) -> (Vec<String>, Vec<String>) {
    let names = |list: &[Firing]| list.iter().map(|f| f.key.source.clone()).collect();
    (names(&check.due), names(&check.missed))
}

const NONE: (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());

#[test]
fn fires_once_at_the_time_and_stays_pending_until_dismissed() {
    let sources = [alarm("a.md", civil(9, 14, 0), "")];
    let mut state = AlarmState::default();
    assert_eq!(fired(&state.check(&sources, &now(9, 13, 59))), NONE);
    let check = state.check(&sources, &now(9, 14, 0));
    assert_eq!(fired(&check), (vec!["a.md".to_owned()], vec![]));
    assert_eq!(
        (check.due[0].kind, check.due[0].missed),
        (SourceKind::Alarm, false)
    );
    assert_eq!(check.due[0].fire_at, now(9, 14, 0).timestamp());
    assert_eq!(fired(&state.check(&sources, &now(9, 14, 1))), NONE);
    assert_eq!(state.pending().len(), 1);

    // fechar o app sem dispensar não perde o alarme
    let mut restored = AlarmState::from_text(&state.to_text()).unwrap();
    assert_eq!(restored, state);
    assert_eq!(fired(&restored.check(&sources, &now(10, 9, 0))), NONE);
    assert_eq!(restored.pending().len(), 1);

    let key = restored.pending()[0].key.clone();
    assert!(restored.dismiss(&key));
    assert!(!restored.dismiss(&key));
    assert!(restored.pending().is_empty());
    assert_eq!(fired(&restored.check(&sources, &now(9, 14, 0))), NONE);
}

#[test]
fn reminders_of_events_and_tasks() {
    let mut event = Event::new(When::DateTime(civil(9, 15, 0)));
    let silent = Source::Event {
        id: "s.md".into(),
        event: event.clone(),
    };
    event.reminders = vec![60, 10, 10];
    let sources = [
        silent,
        Source::Event {
            id: "e.md".into(),
            event,
        },
        Source::Task {
            id: "t1".into(),
            at: civil(9, 14, 30),
            minutes_before: vec![],
        },
    ];
    let mut state = AlarmState::default();
    state.check(&sources, &now(9, 13, 0));
    let one = state.check(&sources, &now(9, 14, 0));
    assert_eq!(
        (one.due[0].key.minutes_before, one.due[0].kind),
        (60, SourceKind::Event)
    );
    let two = state.check(&sources, &now(9, 14, 30));
    assert_eq!(
        (two.due[0].key.source.as_str(), two.due[0].kind),
        ("t1", SourceKind::Task)
    );
    let three = state.check(&sources, &now(9, 14, 50));
    assert_eq!(three.due.len(), 1);
    assert_eq!(three.due[0].key.minutes_before, 10);
    assert_eq!(state.pending().len(), 3);
}

#[test]
fn alarms_missed_while_closed_are_reported() {
    let sources = [
        alarm("unico.md", civil(9, 18, 0), ""),
        alarm("diario.md", civil(1, 8, 0), "every day"),
    ];
    let mut state = AlarmState::default();
    state.check(&sources, &now(9, 12, 0));
    let check = state.check(&sources, &now(12, 9, 0));
    assert_eq!(fired(&check).0, Vec::<String>::new());
    assert_eq!(check.missed.len(), 2);
    let daily = check
        .missed
        .iter()
        .find(|f| f.key.source == "diario.md")
        .unwrap();
    // 10, 11 e 12: mostra o último e conta os anteriores
    assert_eq!(
        (daily.key.occurrence, daily.earlier_missed, daily.missed),
        (civil(12, 8, 0), 2, true)
    );
    assert_eq!(fired(&state.check(&sources, &now(12, 9, 1))), NONE);
}

#[test]
fn first_run_does_not_flood_with_history() {
    let sources = [
        alarm("diario.md", civil(1, 8, 0), "every day"),
        alarm("agora.md", civil(9, 11, 59), ""),
    ];
    let mut state = AlarmState::default();
    assert_eq!(
        fired(&state.check(&sources, &now(9, 12, 0))),
        (vec!["agora.md".to_owned()], vec![])
    );
}

#[test]
fn alarm_created_for_the_current_minute_still_fires() {
    let mut state = AlarmState::default();
    state.check(&[], &now(9, 14, 0));
    let sources = [alarm("novo.md", civil(9, 14, 0), "")];
    assert_eq!(
        fired(&state.check(&sources, &plus(&now(9, 14, 0), 30))).0,
        ["novo.md"]
    );
}

#[test]
fn clock_moving_back_does_not_fire_again() {
    let sources = [alarm("a.md", civil(9, 14, 0), "")];
    let mut state = AlarmState::default();
    state.check(&sources, &now(9, 13, 0));
    let key = state.check(&sources, &now(9, 14, 0)).due[0].key.clone();
    state.dismiss(&key);
    assert_eq!(fired(&state.check(&sources, &now(9, 13, 0))), NONE);
    assert_eq!(fired(&state.check(&sources, &now(9, 14, 0))), NONE);
}

#[test]
fn snooze_brings_it_back_after_5_10_or_15_minutes() {
    for (snooze, minutes) in [(Snooze::Five, 5), (Snooze::Ten, 10), (Snooze::Fifteen, 15)] {
        let sources = [alarm("a.md", civil(9, 14, 0), "")];
        let mut state = AlarmState::default();
        let key = state.check(&sources, &now(9, 14, 0)).due[0].key.clone();
        assert!(state.snooze(&key, snooze, &now(9, 14, 0)));
        assert_eq!(
            state.next_wake(&sources, &now(9, 14, 0)),
            Some(now(9, 14, minutes).timestamp())
        );
        let mut state = AlarmState::from_text(&state.to_text()).unwrap();
        assert_eq!(
            fired(&state.check(&sources, &now(9, 14, minutes - 1))),
            NONE
        );
        let again = state.check(&sources, &now(9, 14, minutes));
        assert_eq!(fired(&again).0, ["a.md"]);
        assert_eq!(again.due[0].snoozed_until, None);
        assert_eq!(state.pending().len(), 1);
    }
}

#[test]
fn snooze_that_expires_while_closed_is_missed() {
    let sources = [alarm("a.md", civil(9, 14, 0), "")];
    let mut state = AlarmState::default();
    let key = state.check(&sources, &now(9, 14, 0)).due[0].key.clone();
    state.snooze(&key, Snooze::Five, &now(9, 14, 0));
    assert_eq!(
        fired(&state.check(&sources, &now(10, 9, 0))),
        (vec![], vec!["a.md".to_owned()])
    );
    let unknown = Key {
        source: "x".into(),
        ..key
    };
    assert!(!state.snooze(&unknown, Snooze::Five, &now(10, 9, 0)));
}

/// Um estado que já conferiu uma agenda sem nada, como num aparelho em uso.
fn in_use() -> AlarmState {
    let mut state = AlarmState::default();
    state.check(&[], &now(9, 12, 0));
    // Passa pelo disco, como entre duas execuções.
    AlarmState::from_text(&state.to_text()).unwrap()
}

#[test]
fn a_reminder_that_arrives_late_is_shown_once_as_missed() {
    let mut state = in_use();
    let sources = [alarm("sync.md", civil(8, 9, 0), "")];
    let check = state.check(&sources, &now(9, 12, 1));
    assert_eq!(fired(&check), (vec![], vec!["sync.md".to_owned()]));
    assert_eq!(fired(&state.check(&sources, &now(9, 12, 2))), NONE);

    let key = state.pending()[0].key.clone();
    assert!(state.dismiss(&key));
    // Some e volta, como num sincronizador: dispensado continua dispensado.
    state.check(&[], &now(9, 13, 0));
    let mut state = AlarmState::from_text(&state.to_text()).unwrap();
    assert_eq!(fired(&state.check(&sources, &now(9, 14, 0))), NONE);
    assert!(state.pending().is_empty());
}

#[test]
fn a_late_series_gives_one_missed_notice() {
    let mut state = in_use();
    let sources = [alarm("diario.md", civil(1, 8, 0), "every day")];
    let check = state.check(&sources, &now(9, 12, 1));
    // Só os últimos 7 dias contam: do dia 3 ao 9.
    assert_eq!(check.missed.len(), 1);
    assert_eq!(
        (
            check.missed[0].key.occurrence,
            check.missed[0].earlier_missed
        ),
        (civil(9, 8, 0), 6)
    );
    assert_eq!(fired(&state.check(&sources, &now(9, 12, 2))), NONE);
}

#[test]
fn a_late_reminder_older_than_a_week_is_left_alone() {
    let mut state = in_use();
    let sources = [alarm("velho.md", civil(1, 8, 0), "")];
    assert_eq!(fired(&state.check(&sources, &now(9, 12, 1))), NONE);
}

#[test]
fn a_state_from_before_the_catalog_does_not_report_the_past() {
    let sources = [alarm("a.md", civil(8, 9, 0), "")];
    let mut state =
        AlarmState::from_text("scriba-alarms 1\nlast-checked\t2026-12-09T15:00:00Z\n").unwrap();
    assert_eq!(fired(&state.check(&sources, &now(9, 12, 1))), NONE);
    // Daí em diante a agenda está registrada.
    assert_eq!(fired(&state.check(&sources, &now(9, 12, 2))), NONE);
}

#[test]
fn renaming_a_note_does_not_report_it_again() {
    let mut state = in_use();
    state.check(&[alarm("antes.md", civil(9, 12, 30), "")], &now(9, 12, 1));
    let key = state
        .check(&[alarm("antes.md", civil(9, 12, 30), "")], &now(9, 12, 30))
        .due[0]
        .key
        .clone();
    state.dismiss(&key);
    let renamed = [alarm("depois.md", civil(9, 12, 30), "")];
    assert_eq!(fired(&state.check(&renamed, &now(9, 15, 0))), NONE);
}

#[test]
fn only_a_single_reminder_moved_into_the_past_is_reported() {
    let mut state = in_use();
    let before = [
        alarm("unico.md", civil(20, 9, 0), ""),
        alarm("serie.md", civil(20, 9, 0), "every day"),
    ];
    state.check(&before, &now(9, 12, 1));
    let after = [
        alarm("unico.md", civil(8, 9, 0), ""),
        alarm("serie.md", civil(1, 10, 0), "every day"),
    ];
    assert_eq!(
        fired(&state.check(&after, &now(9, 12, 2))),
        (vec![], vec!["unico.md".to_owned()])
    );
}

#[test]
fn next_wake_is_the_earliest_future_firing() {
    let mut yearly = Event::new(When::DateTime(civil(8, 10, 0)));
    yearly.repeat = Repeat::parse("every year");
    yearly.reminders = vec![30];
    let sources = [
        Source::Event {
            id: "y.md".into(),
            event: yearly,
        },
        alarm("passado.md", civil(1, 8, 0), ""),
        alarm("amanha.md", civil(10, 8, 0), ""),
    ];
    let state = AlarmState::default();
    assert_eq!(
        state.next_wake(&sources, &now(9, 12, 0)),
        Some(now(10, 8, 0).timestamp())
    );
    let next_year = date(2027, 12, 8)
        .at(9, 30, 0, 0)
        .to_zoned(tz())
        .unwrap()
        .timestamp();
    assert_eq!(
        state.next_wake(&sources[..2], &now(9, 12, 0)),
        Some(next_year)
    );
    assert_eq!(state.next_wake(&sources[1..2], &now(9, 12, 0)), None);
    assert_eq!(state.next_wake(&[], &now(9, 12, 0)), None);
}

#[test]
fn wall_clock_alarms_follow_dst() {
    let ny = TimeZone::get("America/New_York").unwrap();
    let before = date(2026, 3, 8)
        .at(0, 0, 0, 0)
        .to_zoned(ny.clone())
        .unwrap();
    let sources = [alarm("a.md", date(2026, 3, 8).at(2, 30, 0, 0), "")];
    let state = AlarmState::default();
    let wake = state.next_wake(&sources, &before).unwrap().to_zoned(ny);
    assert_eq!(wake.strftime("%H:%M %:z").to_string(), "03:30 -04:00");
}

#[test]
fn state_text_survives_odd_ids_and_rejects_garbage() {
    let sources = [alarm("pasta\ta\n\\ção.md", civil(9, 14, 0), "")];
    let mut state = AlarmState::default();
    let key = state.check(&sources, &now(9, 14, 0)).due[0].key.clone();
    assert_eq!(AlarmState::from_text(&state.to_text()).unwrap(), state);
    state.dismiss(&key);
    assert_eq!(AlarmState::from_text(&state.to_text()).unwrap(), state);
    assert_eq!(
        AlarmState::from_text(&state.to_text().replace('\n', "\r\n")).unwrap(),
        state
    );
    let empty = AlarmState::default();
    assert_eq!(AlarmState::from_text(&empty.to_text()).unwrap(), empty);
    for garbage in ["", "lixo", "scriba-alarms 1\npending\tx\n"] {
        assert!(
            matches!(AlarmState::from_text(garbage), Err(TimeError::InvalidState)),
            "{garbage:?}"
        );
    }
}
