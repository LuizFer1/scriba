use std::collections::HashMap;

use jiff::civil::date;
use jiff::tz::TimeZone;

use super::*;
use crate::time::Stamp;
use crate::time::timelog::{Kind, Session};

fn tz() -> TimeZone {
    TimeZone::get("America/Sao_Paulo").unwrap()
}

fn session(start: &str, end: &str, task: Option<&str>) -> Session {
    let stamp = |s: &str| Stamp::parse(&format!("{s}:00-03:00")).unwrap();
    let mut session = Session::new(stamp(start), stamp(end));
    session.task = task.map(String::from);
    session
}

fn tasks() -> HashMap<String, TaskMeta> {
    let meta = TaskMeta {
        description: "Revisar \"plano\", parte 1".into(),
        note: Some("Projetos/Plano.md".into()),
        tags: vec!["trabalho".into(), "ação".into(), "trabalho".into()],
    };
    HashMap::from([("t1".to_owned(), meta)])
}

fn key(value: &str) -> Option<String> {
    Some(value.to_owned())
}

#[test]
fn totals_per_day_split_by_task_note_and_tag() {
    let mut loose = session("2026-12-09T11:00", "2026-12-09T11:30", None);
    loose.note = Some("Diário.md".into());
    let sessions = [
        session("2026-12-09T23:00", "2026-12-10T00:30", Some("t1")),
        loose,
        session("2026-12-09T12:00", "2026-12-09T12:10", Some("sumida")),
    ];
    let days = totals(&sessions, &tasks(), Period::Day, &tz());
    assert_eq!(
        days.iter()
            .map(|d| (d.start, d.seconds))
            .collect::<Vec<_>>(),
        vec![
            (date(2026, 12, 9), 3600 + 1800 + 600),
            (date(2026, 12, 10), 1800),
        ]
    );
    let first = &days[0];
    assert_eq!(
        first.by_task,
        BTreeMap::from([(None, 1800), (key("sumida"), 600), (key("t1"), 3600)])
    );
    assert_eq!(
        first.by_note,
        BTreeMap::from([
            (None, 600),
            (key("Diário.md"), 1800),
            (key("Projetos/Plano.md"), 3600)
        ])
    );
    // cada tag recebe o tempo inteiro, uma vez
    assert_eq!(
        first.by_tag,
        BTreeMap::from([(None, 2400), (key("ação"), 3600), (key("trabalho"), 3600)])
    );
}

#[test]
fn weeks_start_on_monday_and_cross_years_and_months_split() {
    let sessions = [
        session("2026-12-27T10:00", "2026-12-27T11:00", None), // domingo
        session("2026-12-28T10:00", "2026-12-28T11:00", None), // segunda
        session("2026-12-31T23:00", "2027-01-01T01:00", None),
        session("2027-01-03T10:00", "2027-01-03T11:00", None), // domingo
    ];
    let weeks = totals(&sessions, &HashMap::new(), Period::Week, &tz());
    assert_eq!(
        weeks
            .iter()
            .map(|w| (w.start, w.seconds / 3600))
            .collect::<Vec<_>>(),
        vec![(date(2026, 12, 21), 1), (date(2026, 12, 28), 4),]
    );
    let months = totals(&sessions, &HashMap::new(), Period::Month, &tz());
    assert_eq!(
        months
            .iter()
            .map(|m| (m.start, m.seconds / 3600))
            .collect::<Vec<_>>(),
        vec![(date(2026, 12, 1), 3), (date(2027, 1, 1), 2),]
    );
    assert!(totals(&[], &HashMap::new(), Period::Day, &tz()).is_empty());
}

#[test]
fn csv_is_quoted_split_by_day_and_sorted() {
    let mut pomodoro = session("2026-12-09T23:50", "2026-12-10T00:10", Some("t1"));
    pomodoro.kind = Kind::Pomodoro;
    pomodoro.completed = Some(true);
    let mut loose = session("2026-12-09T08:00", "2026-12-09T08:01", None);
    loose.note = Some("a\"b,c.md".into());
    let csv = to_csv(&[pomodoro, loose], &tasks(), &tz());
    let expected = concat!(
        "date,start,end,duration_seconds,task_id,task,note,tags,kind,completed\r\n",
        "2026-12-09,2026-12-09T08:00:00-03:00,2026-12-09T08:01:00-03:00,60,,,\"a\"\"b,c.md\",,manual,\r\n",
        "2026-12-09,2026-12-09T23:50:00-03:00,2026-12-10T00:00:00-03:00,600,t1,\"Revisar \"\"plano\"\", parte 1\",Projetos/Plano.md,trabalho ação,pomodoro,false\r\n",
        "2026-12-10,2026-12-10T00:00:00-03:00,2026-12-10T00:10:00-03:00,600,t1,\"Revisar \"\"plano\"\", parte 1\",Projetos/Plano.md,trabalho ação,pomodoro,true\r\n",
    );
    assert_eq!(csv, expected);
    assert_eq!(to_csv(&[], &tasks(), &tz()).lines().count(), 1);
}

#[test]
fn dashboard_counts_today_this_week_and_pomodoros() {
    let pomodoro = |start: &str, end: &str, completed: bool| {
        let mut s = session(start, end, None);
        s.kind = Kind::Pomodoro;
        s.completed = Some(completed);
        s
    };
    let sessions = [
        pomodoro("2026-12-09T09:00", "2026-12-09T09:25", true),
        pomodoro("2026-12-09T10:00", "2026-12-09T10:10", false),
        pomodoro("2026-12-08T09:00", "2026-12-08T09:25", true),
        session("2026-12-06T09:00", "2026-12-06T10:00", None), // domingo anterior
        session("2026-12-06T23:00", "2026-12-07T00:30", None),
    ];
    let now = date(2026, 12, 9).at(18, 0, 0, 0).to_zoned(tz()).unwrap();
    assert_eq!(
        dashboard(&sessions, &now),
        Dashboard {
            today_seconds: 35 * 60,
            week_seconds: (35 + 25 + 30) * 60,
            pomodoros_today: 1,
        }
    );
}
