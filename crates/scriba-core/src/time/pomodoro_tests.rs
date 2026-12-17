use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::{Span, Zoned};

use super::*;
use crate::time::TimeError;
use crate::time::timelog::Kind;

/// `minutes:seconds` depois das 09:00 de 2026-12-09 em São Paulo.
fn at(minutes: i64, seconds: i64) -> Zoned {
    let tz = TimeZone::get("America/Sao_Paulo").unwrap();
    let base = date(2026, 12, 9).at(9, 0, 0, 0).to_zoned(tz).unwrap();
    base.checked_add(Span::new().minutes(minutes).seconds(seconds))
        .unwrap()
}

fn pomodoro() -> Pomodoro {
    let mut p = Pomodoro::new(PomodoroConfig::default());
    p.set_task(Some("abc".into()), Some("Plano.md".into()), &at(0, 0));
    p
}

fn lengths(outcome: &Outcome) -> Vec<(i64, Option<bool>)> {
    outcome
        .sessions
        .iter()
        .map(|s| (s.seconds(), s.completed))
        .collect()
}

#[test]
fn default_config_is_25_5_15_every_4() {
    let c = PomodoroConfig::default();
    assert_eq!(
        (
            c.focus_minutes,
            c.short_break_minutes,
            c.long_break_minutes,
            c.long_break_every
        ),
        (25, 5, 15, 4)
    );
}

#[test]
fn completed_focus_logs_the_task_and_ends_at_the_deadline() {
    let mut p = pomodoro();
    assert_eq!((p.phase(), p.status()), (Phase::Focus, Status::Idle));
    assert_eq!(p.start(&at(0, 0)), Outcome::default());
    assert_eq!(p.remaining_seconds(&at(10, 0)), 15 * 60);
    assert_eq!(p.deadline(), Some(at(25, 0).timestamp()));
    assert_eq!(p.tick(&at(24, 59)), Outcome::default());
    // o tick atrasado (notebook suspenso) não conta o tempo além do prazo
    let outcome = p.tick(&at(600, 0));
    assert_eq!(outcome.finished, Some(Phase::Focus));
    assert_eq!(lengths(&outcome), vec![(1500, Some(true))]);
    let s = &outcome.sessions[0];
    assert_eq!(
        (s.kind.clone(), s.task.as_deref(), s.note.as_deref()),
        (Kind::Pomodoro, Some("abc"), Some("Plano.md"))
    );
    assert_eq!(s.end.to_string(), "2026-12-09T09:25:00-03:00");
    assert_eq!(
        (p.phase(), p.status(), p.completed_cycles()),
        (Phase::ShortBreak, Status::Idle, 1)
    );
    assert_eq!(p.tick(&at(601, 0)), Outcome::default());
}

#[test]
fn full_cycle_has_a_long_break_every_four_focus_and_breaks_log_nothing() {
    let mut p = pomodoro();
    let mut minute = 0;
    let mut breaks = Vec::new();
    for _ in 0..4 {
        p.start(&at(minute, 0));
        minute += 25;
        assert_eq!(p.tick(&at(minute, 0)).finished, Some(Phase::Focus));
        breaks.push(p.phase());
        p.start(&at(minute, 0));
        minute += 15;
        let outcome = p.tick(&at(minute, 0));
        assert!(outcome.finished.is_some() && outcome.sessions.is_empty());
        assert_eq!(p.phase(), Phase::Focus);
    }
    use Phase::{LongBreak as L, ShortBreak as S};
    assert_eq!(breaks, vec![S, S, S, L]);
    assert_eq!(p.completed_cycles(), 4);
}

#[test]
fn paused_time_is_excluded_and_only_the_last_stretch_is_completed() {
    let mut p = pomodoro();
    p.start(&at(0, 0));
    let first = p.pause(&at(10, 0));
    assert_eq!(lengths(&first), vec![(600, Some(false))]);
    assert_eq!(p.pause(&at(11, 0)), Outcome::default());
    assert_eq!(p.remaining_seconds(&at(60, 0)), 900);
    assert_eq!(p.deadline(), None);
    assert_eq!(p.tick(&at(60, 0)), Outcome::default());
    p.resume(&at(60, 0));
    let last = p.tick(&at(75, 0));
    assert_eq!(lengths(&last), vec![(900, Some(true))]);
    assert_eq!(
        last.sessions[0].start.to_string(),
        "2026-12-09T10:00:00-03:00"
    );
}

#[test]
fn interrupted_focus_records_the_partial_time() {
    let mut p = pomodoro();
    p.start(&at(0, 0));
    let stopped = p.stop(&at(7, 30));
    assert_eq!(lengths(&stopped), vec![(450, Some(false))]);
    assert_eq!(stopped.finished, None);
    assert_eq!(
        (p.phase(), p.status(), p.completed_cycles()),
        (Phase::Focus, Status::Idle, 0)
    );

    p.start(&at(10, 0));
    let skipped = p.skip(&at(12, 0));
    assert_eq!(lengths(&skipped), vec![(120, Some(false))]);
    assert_eq!(
        (p.phase(), p.status(), p.completed_cycles()),
        (Phase::ShortBreak, Status::Idle, 0)
    );
    assert!(p.skip(&at(13, 0)).sessions.is_empty());
    assert_eq!(p.phase(), Phase::Focus);
}

#[test]
fn stop_or_pause_after_the_deadline_still_completes() {
    let mut p = pomodoro();
    p.start(&at(0, 0));
    let outcome = p.stop(&at(40, 0));
    assert_eq!(lengths(&outcome), vec![(1500, Some(true))]);
    assert_eq!(outcome.finished, Some(Phase::Focus));

    let mut p = pomodoro();
    p.start(&at(0, 0));
    assert_eq!(p.pause(&at(26, 0)).finished, Some(Phase::Focus));
    assert_eq!((p.phase(), p.status()), (Phase::ShortBreak, Status::Idle));
}

#[test]
fn without_a_task_focus_is_still_logged() {
    let mut p = Pomodoro::new(PomodoroConfig::default());
    p.start(&at(0, 0));
    let outcome = p.tick(&at(25, 0));
    assert_eq!(outcome.sessions[0].task, None);
}

#[test]
fn changing_the_task_mid_focus_splits_the_time() {
    let mut p = pomodoro();
    p.start(&at(0, 0));
    let first = p.set_task(Some("xyz".into()), None, &at(5, 0));
    assert_eq!(first.sessions[0].task.as_deref(), Some("abc"));
    assert_eq!(lengths(&first), vec![(300, Some(false))]);
    let last = p.tick(&at(25, 0));
    assert_eq!(last.sessions[0].task.as_deref(), Some("xyz"));
    assert_eq!(lengths(&last), vec![(1200, Some(true))]);
}

#[test]
fn clock_going_backwards_never_yields_negative_time() {
    let mut p = pomodoro();
    p.start(&at(10, 0));
    assert_eq!(p.remaining_seconds(&at(0, 0)), 1500);
    assert_eq!(p.stop(&at(0, 0)), Outcome::default());
}

#[test]
fn state_survives_a_restart() {
    let mut p = pomodoro();
    p.start(&at(0, 0));
    p.pause(&at(3, 0));
    let mut q = Pomodoro::from_text(&p.to_text()).unwrap();
    assert_eq!(q, p);
    q.resume(&at(100, 0));
    let r = Pomodoro::from_text(&q.to_text()).unwrap();
    assert_eq!(r, q);
    assert_eq!(r.remaining_seconds(&at(101, 0)), 21 * 60);

    let mut odd = Pomodoro::new(PomodoroConfig {
        focus_minutes: 50,
        short_break_minutes: 10,
        long_break_minutes: 30,
        long_break_every: 0,
    });
    odd.set_task(None, Some("a\\b\nc = d".into()), &at(0, 0));
    assert_eq!(Pomodoro::from_text(&odd.to_text()).unwrap(), odd);
    assert_eq!(
        Pomodoro::from_text(&p.to_text().replace('\n', "\r\n")).unwrap(),
        p
    );
    assert!(matches!(
        Pomodoro::from_text("lixo"),
        Err(TimeError::InvalidState)
    ));
    assert!(matches!(
        Pomodoro::from_text(""),
        Err(TimeError::InvalidState)
    ));
}

#[test]
fn zero_long_break_every_means_never() {
    let mut p = Pomodoro::new(PomodoroConfig {
        long_break_every: 0,
        ..PomodoroConfig::default()
    });
    p.start(&at(0, 0));
    p.tick(&at(25, 0));
    assert_eq!(p.phase(), Phase::ShortBreak);
}

#[test]
fn start_after_a_missed_deadline_reports_the_finished_focus() {
    let mut p = pomodoro();
    p.start(&at(0, 0));
    let outcome = p.start(&at(30, 0));
    assert_eq!(outcome.finished, Some(Phase::Focus));
    assert_eq!((p.phase(), p.status()), (Phase::ShortBreak, Status::Idle));
}

#[test]
fn next_phase_follows_the_rule_tick_uses() {
    let mut p = pomodoro();
    assert_eq!(p.next_phase(), Phase::ShortBreak);
    p.completed = 3;
    assert_eq!(p.next_phase(), Phase::LongBreak);
    p.config.long_break_every = 0;
    assert_eq!(p.next_phase(), Phase::ShortBreak);
    p.phase = Phase::ShortBreak;
    assert_eq!(p.next_phase(), Phase::Focus);
    p.phase = Phase::LongBreak;
    assert_eq!(p.next_phase(), Phase::Focus);
}
