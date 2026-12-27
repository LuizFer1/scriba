use std::fs;

use jiff::civil::date;
use jiff::tz::TimeZone;

use super::*;
use crate::time::{Stamp, TimeError};

fn stamp(text: &str) -> Stamp {
    Stamp::parse(text).unwrap()
}

fn tz(name: &str) -> TimeZone {
    TimeZone::get(name).unwrap()
}

fn session(start: &str, end: &str) -> Session {
    Session::new(stamp(start), stamp(end))
}

const LINE: &str = "- 2026-12-09T14:00:00-03:00 → 2026-12-09T14:25:00-03:00 | task:: abc123 | kind:: pomodoro | completed:: true | note:: Projetos/Plano.md";

#[test]
fn formats_the_documented_line() {
    let mut s = session("2026-12-09T14:00:00-03:00", "2026-12-09T14:25:00-03:00");
    s.task = Some("abc123".into());
    s.kind = Kind::Pomodoro;
    s.completed = Some(true);
    s.note = Some("Projetos/Plano.md".into());
    assert_eq!(s.format_line().unwrap(), LINE);
    assert_eq!(Session::parse_line(LINE), Some(s));
}

#[test]
fn round_trips_accents_pipes_unknown_fields_and_offsets() {
    let mut s = session("2026-12-09T23:00:00+05:30", "2026-12-10T01:00:00+05:30");
    s.task = Some("tarefa-ção".into());
    s.kind = Kind::Other("reunião".into());
    s.extra = vec![
        ("device".into(), "note book".into()),
        ("x".into(), "".into()),
    ];
    s.note = Some("Anotações/A | B:: C.md".into());
    let line = s.format_line().unwrap();
    assert_eq!(Session::parse_line(&line), Some(s));
}

#[test]
fn minimal_hand_written_line_is_manual() {
    let s = Session::parse_line("- 2026-12-09T14:00:00-03:00 → 2026-12-09T14:25:00-03:00").unwrap();
    assert_eq!(
        (s.kind.clone(), s.task.clone(), s.completed, s.seconds()),
        (Kind::Manual, None, None, 1500)
    );
    assert_eq!(Session::parse_line(&s.format_line().unwrap()), Some(s));
}

#[test]
fn rejects_lines_it_does_not_understand() {
    for line in [
        "",
        "# Dezembro",
        "- comprar pão",
        "- 2026-12-09T14:00:00-03:00",
        "- 2026-12-09T14:00:00 → 2026-12-09T14:25:00",
        "- 2026-13-09T14:00:00-03:00 → 2026-12-09T14:25:00-03:00",
        "- 2026-12-09T15:00:00-03:00 → 2026-12-09T14:00:00-03:00",
        "- 2026-12-09T14:00:00-03:00 → 2026-12-09T14:25:00-03:00 | solto",
    ] {
        assert_eq!(Session::parse_line(line), None, "{line}");
    }
}

#[test]
fn format_refuses_values_that_would_break_the_line() {
    let base = session("2026-12-09T14:00:00-03:00", "2026-12-09T14:25:00-03:00");
    for (task, note) in [
        (Some("a | b"), None),
        (Some("a\nb"), None),
        (None, Some("a\r\n.md")),
        (Some(" a"), None),
    ] {
        let mut s = base.clone();
        s.task = task.map(String::from);
        s.note = note.map(String::from);
        assert!(
            matches!(s.format_line(), Err(TimeError::InvalidField(_))),
            "{s:?}"
        );
    }
}

#[test]
fn log_file_preserves_every_byte() {
    let text =
        format!("\u{feff}# Dezembro\r\n\r\n{LINE}\r\nanotação solta  \n- 2026 quebrado\n{LINE}");
    let log = LogFile::parse(&text);
    assert_eq!(log.to_text(), text);
    assert_eq!(log.sessions().count(), 2);
    assert_eq!(LogFile::parse("").to_text(), "");
    // BOM na primeira linha não esconde a sessão
    assert_eq!(
        LogFile::parse(&format!("\u{feff}{LINE}\n"))
            .sessions()
            .count(),
        1
    );
}

#[test]
fn append_goes_to_the_month_of_the_start() {
    let s = session("2026-12-31T23:50:00-03:00", "2027-01-01T00:10:00-03:00");
    let append = plan_append(&s).unwrap();
    assert_eq!(
        append.path,
        [".scriba", "time", "2026-12.md"]
            .iter()
            .collect::<std::path::PathBuf>()
    );
    assert_eq!(append.line, s.format_line().unwrap());
}

#[test]
fn append_creates_folders_and_respects_existing_line_endings() {
    let dir = tempfile::tempdir().unwrap();
    let s = session("2026-12-09T14:00:00-03:00", "2026-12-09T14:25:00-03:00");
    let line = s.format_line().unwrap();
    let path = append_session(dir.path(), &s).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("{line}\n"));

    fs::write(&path, "# meu\r\nsem quebra no fim").unwrap();
    append_session(dir.path(), &s).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("# meu\r\nsem quebra no fim\r\n{line}\r\n")
    );
}

#[cfg(unix)]
#[test]
fn a_month_that_is_a_link_to_outside_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::NamedTempFile::new().unwrap();
    let month = dir.path().join(month_path(2026, 12));
    fs::create_dir_all(month.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(outside.path(), &month).unwrap();
    let s = session("2026-12-09T14:00:00-03:00", "2026-12-09T14:25:00-03:00");
    assert!(append_session(dir.path(), &s).is_err());
    assert_eq!(fs::read_to_string(outside.path()).unwrap(), "");
}

#[test]
fn reads_sessions_around_a_range_and_ignores_missing_files() {
    let dir = tempfile::tempdir().unwrap();
    for start in ["2026-10-01", "2026-11-30", "2026-12-15", "2027-01-01"] {
        let s = session(
            &format!("{start}T23:00:00-03:00"),
            &format!("{start}T23:30:00-03:00"),
        );
        append_session(dir.path(), &s).unwrap();
    }
    let read = read_range(dir.path(), date(2026, 12, 1), date(2026, 12, 31)).unwrap();
    assert_eq!(read.len(), 3);
    assert!(
        read_range(
            &dir.path().join("vazio"),
            date(2026, 1, 1),
            date(2026, 1, 2)
        )
        .unwrap()
        .is_empty()
    );
}

fn slices(start: &str, end: &str, zone: &str) -> Vec<(jiff::civil::Date, i64)> {
    split_by_day(&session(start, end), &tz(zone))
        .iter()
        .map(|s| (s.date, s.seconds()))
        .collect()
}

#[test]
fn splits_across_midnight_and_month() {
    assert_eq!(
        slices(
            "2026-11-30T23:30:00-03:00",
            "2026-12-01T00:45:00-03:00",
            "America/Sao_Paulo"
        ),
        vec![(date(2026, 11, 30), 1800), (date(2026, 12, 1), 2700)]
    );
    // termina exatamente à meia-noite: não cria fatia vazia no dia seguinte
    assert_eq!(
        slices(
            "2026-12-09T23:00:00-03:00",
            "2026-12-10T00:00:00-03:00",
            "America/Sao_Paulo"
        ),
        vec![(date(2026, 12, 9), 3600)]
    );
}

#[test]
fn split_follows_dst_days() {
    // 23 horas em Nova York no início do horário de verão, 25 no fim
    let spring = slices(
        "2026-03-07T12:00:00-05:00",
        "2026-03-09T00:00:00-04:00",
        "America/New_York",
    );
    assert_eq!(spring[1], (date(2026, 3, 8), 23 * 3600));
    let autumn = slices(
        "2026-10-31T12:00:00-04:00",
        "2026-11-02T00:00:00-05:00",
        "America/New_York",
    );
    assert_eq!(autumn[1], (date(2026, 11, 1), 25 * 3600));
    // em São Paulo a meia-noite de 2018-11-04 não existiu
    assert_eq!(
        slices(
            "2018-11-03T23:00:00-03:00",
            "2018-11-04T02:00:00-02:00",
            "America/Sao_Paulo"
        ),
        vec![(date(2018, 11, 3), 3600), (date(2018, 11, 4), 3600)]
    );
}

#[test]
fn split_uses_the_viewer_zone_and_keeps_empty_sessions_out() {
    assert_eq!(
        slices(
            "2026-12-10T01:00:00+00:00",
            "2026-12-10T02:00:00+00:00",
            "America/Sao_Paulo"
        ),
        vec![(date(2026, 12, 9), 3600)]
    );
    assert!(
        slices(
            "2026-12-09T14:00:00-03:00",
            "2026-12-09T14:00:00-03:00",
            "America/Sao_Paulo"
        )
        .is_empty()
    );
}

#[test]
fn running_session_round_trips_and_closes() {
    let mut running = RunningSession::start(stamp("2026-12-09T14:00:00-03:00"), Some("abc".into()));
    running.note = Some("Pasta/Nota | ç.md".into());
    assert_eq!(
        RunningSession::parse(&running.format().unwrap()),
        Some(running.clone())
    );

    running.heartbeat(stamp("2026-12-09T14:10:00-03:00"));
    let recovered = running.close(running.last_alive);
    assert_eq!(
        (recovered.seconds(), recovered.kind.clone()),
        (600, Kind::Stopwatch)
    );
    assert_eq!(
        (recovered.task.as_deref(), recovered.note.as_deref()),
        (Some("abc"), Some("Pasta/Nota | ç.md"))
    );
    // relógio que voltou não gera duração negativa
    assert_eq!(
        running.close(stamp("2026-12-09T13:00:00-03:00")).seconds(),
        0
    );
}

#[test]
fn running_session_survives_restart_through_the_state_file() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(load_running(dir.path()).unwrap(), None);
    let running = RunningSession::start(stamp("2026-12-09T14:00:00-03:00"), None);
    save_running(dir.path(), &running).unwrap();
    assert_eq!(load_running(dir.path()).unwrap(), Some(running));
    clear_running(dir.path()).unwrap();
    clear_running(dir.path()).unwrap();
    assert_eq!(load_running(dir.path()).unwrap(), None);
}

#[test]
fn unreadable_running_state_is_an_error_not_a_silent_discard() {
    let dir = tempfile::tempdir().unwrap();
    let running = RunningSession::start(stamp("2026-12-09T14:00:00-03:00"), None);
    save_running(dir.path(), &running).unwrap();
    fs::write(dir.path().join(".scriba/time/running"), "lixo").unwrap();
    assert!(matches!(
        load_running(dir.path()),
        Err(TimeError::InvalidState)
    ));
}

#[test]
fn stamp_truncates_to_seconds_and_keeps_offset() {
    let z = date(2026, 12, 9)
        .at(14, 0, 1, 999_000_000)
        .to_zoned(tz("America/Sao_Paulo"))
        .unwrap();
    let s = Stamp::from_zoned(&z);
    assert_eq!(s.to_string(), "2026-12-09T14:00:01-03:00");
    assert_eq!(Stamp::parse(&s.to_string()), Some(s));
    assert_eq!(
        Stamp::parse("2026-12-09T14:00:00Z")
            .map(|s| s.to_string())
            .as_deref(),
        Some("2026-12-09T14:00:00+00:00")
    );
    assert_eq!(Stamp::parse("2026-12-09 14:00"), None);
}

#[test]
fn stamp_with_sub_minute_offset_round_trips() {
    // horário local médio, antes dos fusos padronizados
    let early = date(1900, 1, 1)
        .at(12, 0, 0, 0)
        .to_zoned(tz("America/Sao_Paulo"))
        .unwrap();
    let s = Stamp::from_zoned(&early);
    assert_eq!(Stamp::parse(&s.to_string()), Some(s), "{s}");
}

const OTHER: &str = "- 2026-12-10T09:00:00-03:00 → 2026-12-10T10:00:00-03:00 | kind:: stopwatch";

fn replace_fixture() -> (LogFile, String) {
    let text = format!("# Dezembro\r\n{LINE}\r\nnota solta\r\n{OTHER}");
    (LogFile::parse(&text), text)
}

#[test]
fn replace_session_keeps_other_lines_byte_for_byte() {
    let (mut log, text) = replace_fixture();
    let old = Session::parse_line(LINE).unwrap();
    let new = session("2026-12-09T14:00:00-03:00", "2026-12-09T15:00:00-03:00");
    log.replace_session(&old, new.clone()).unwrap();
    let expected = text.replace(LINE, &new.format_line().unwrap());
    assert_eq!(log.to_text(), expected);
}

#[test]
fn replace_session_refuses_missing_bad_end_and_month_change() {
    let (mut log, text) = replace_fixture();
    let old = Session::parse_line(LINE).unwrap();
    let missing = session("2026-12-01T00:00:00-03:00", "2026-12-01T01:00:00-03:00");
    let good = session("2026-12-09T14:00:00-03:00", "2026-12-09T15:00:00-03:00");
    assert!(log.replace_session(&missing, good.clone()).is_err());
    for end in ["2026-12-09T13:00:00-03:00", "2026-12-09T14:00:00-03:00"] {
        assert!(
            log.replace_session(&old, session("2026-12-09T14:00:00-03:00", end))
                .is_err()
        );
    }
    let moved = session("2027-01-09T14:00:00-03:00", "2027-01-09T15:00:00-03:00");
    assert!(log.replace_session(&old, moved).is_err());
    assert_eq!(log.to_text(), text);
}

#[test]
fn add_session_is_manual_and_listed_in_read_range() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session("2026-12-09T14:00:00-03:00", "2026-12-09T15:00:00-03:00");
    s.kind = Kind::Pomodoro;
    add_session(dir.path(), &s).unwrap();
    let read = read_range(dir.path(), date(2026, 12, 9), date(2026, 12, 9)).unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].kind, Kind::Manual);
    s.end = s.start;
    assert!(add_session(dir.path(), &s).is_err());
}

#[test]
fn replace_session_in_rewrites_month_file_and_leaves_no_temporary() {
    let dir = tempfile::tempdir().unwrap();
    let old = Session::new(
        session("2026-12-09T10:00:00-03:00", "2026-12-09T11:00:00-03:00").start,
        session("2026-12-09T10:00:00-03:00", "2026-12-09T11:00:00-03:00").end,
    );
    let path = add_session(dir.path(), &old).unwrap();
    let new = Session {
        kind: old.kind.clone(),
        ..session("2026-12-09T14:00:00-03:00", "2026-12-09T15:00:00-03:00")
    };
    replace_session_in(dir.path(), &old, new.clone()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(&new.format_line().unwrap()));
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    assert!(replace_session_in(dir.path(), &old, new).is_err());
}
