use jiff::Timestamp;

use super::*;
use crate::time::TimeError;

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + seconds).unwrap()
}

#[test]
fn stopwatch_accumulates_only_while_running() {
    let mut s = Stopwatch::default();
    assert_eq!((s.is_running(), s.elapsed_seconds(at(5))), (false, 0));
    s.start(at(0));
    s.start(at(3));
    assert_eq!(s.elapsed_seconds(at(10)), 10);
    s.pause(at(10));
    s.pause(at(30));
    assert_eq!(s.elapsed_seconds(at(100)), 10);
    s.start(at(100));
    assert_eq!(s.elapsed_seconds(at(105)), 15);
    assert_eq!(s.elapsed_seconds(at(50)), 10);
    assert_eq!(Stopwatch::from_text(&s.to_text()).unwrap(), s);
    s.reset();
    assert_eq!(s, Stopwatch::default());
    assert_eq!(Stopwatch::from_text(&s.to_text()).unwrap(), s);
}

#[test]
fn countdown_finishes_once_even_after_a_restart() {
    let mut c = Countdown::new(60, Some("chá\ncom \\ barra".into()));
    assert_eq!(
        (c.status(), c.remaining_seconds(at(0)), c.deadline()),
        (CountdownStatus::Idle, 60, None)
    );
    c.start(at(0));
    c.pause(at(20));
    assert_eq!(
        (c.status(), c.remaining_seconds(at(500))),
        (CountdownStatus::Paused, 40)
    );
    c.start(at(500));
    assert_eq!(c.deadline(), Some(at(540)));
    let mut restored = Countdown::from_text(&c.to_text()).unwrap();
    assert_eq!(restored, c);
    assert!(!restored.tick(at(539)));
    assert!(restored.tick(at(9000)));
    assert!(!restored.tick(at(9001)));
    assert_eq!(
        (restored.status(), restored.remaining_seconds(at(9001))),
        (CountdownStatus::Finished, 0)
    );
    restored.start(at(9002));
    assert_eq!(restored.status(), CountdownStatus::Finished);
    let again = Countdown::from_text(&restored.to_text()).unwrap();
    assert_eq!(again, restored);
    restored.reset();
    assert_eq!(
        (restored.status(), restored.remaining_seconds(at(0))),
        (CountdownStatus::Idle, 60)
    );
}

#[test]
fn corrupt_blobs_are_errors() {
    for blob in [
        "",
        "x",
        "scriba-countdown 1\nduration=abc\n",
        "scriba-stopwatch 1\n",
    ] {
        assert!(
            matches!(Countdown::from_text(blob), Err(TimeError::InvalidState)),
            "{blob:?}"
        );
    }
    assert!(matches!(
        Stopwatch::from_text("scriba-countdown 1\n"),
        Err(TimeError::InvalidState)
    ));
}
