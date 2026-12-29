use std::time::Duration;

use super::*;

/// O plugin falha com `expected`, e a chamada seguinte já é numa memória nova.
#[track_caller]
fn fails(id: &str, expected: impl Fn(&Failure) -> bool) {
    ends(guest(&Notebook::default()), id, expected);
}

#[track_caller]
fn runs_out_of_time(id: &str) {
    ends(hurried(&Notebook::default()), id, |failure| {
        *failure == Failure::Time
    });
}

#[track_caller]
fn ends(mut engine: Engine, id: &str, expected: impl Fn(&Failure) -> bool) {
    block(&mut engine, "");
    let failure = command(&mut engine, id).unwrap_err();
    assert!(expected(&failure), "{id}: {failure:?}");
    assert_eq!(block(&mut engine, ""), "1 1");
}

#[test]
fn an_endless_loop_runs_out_of_time() {
    runs_out_of_time("loop");
}

#[test]
fn filling_memory_over_and_over_runs_out_of_time() {
    runs_out_of_time("fill");
}

#[test]
fn asking_forever_runs_out_of_time() {
    runs_out_of_time("asks");
}

#[test]
fn memory_has_a_limit() {
    fails("memory", |failure| *failure == Failure::Memory);
}

#[test]
fn endless_recursion_ends_only_the_plugin() {
    fails("recursion", |failure| {
        matches!(failure, Failure::Crashed(_))
    });
}

/// E o motivo fica no registro.
#[test]
fn a_panic_ends_only_the_plugin() {
    fails("panic", |failure| matches!(failure, Failure::Crashed(_)));
    let host = Notebook::default();
    command(&mut guest(&host), "panic").unwrap_err();
    let asked = host.asked.lock().unwrap();
    let [Request::Log { text }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert!(text.contains("de propósito"), "{text}");
}

#[test]
fn a_slow_host_does_not_hold_the_call_forever() {
    let host = Notebook {
        slow: Duration::from_millis(50),
        ..Notebook::default()
    };
    let mut engine = hurried(&host);
    let start = Instant::now();
    assert_eq!(command(&mut engine, "asks"), Err(Failure::Time));
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn requests_and_writes_have_a_limit_per_call() {
    let host = Notebook::default();
    let mut engine = guest(&host);
    for _ in 0..2 {
        let refused = command(&mut engine, "count").unwrap().error;
        assert_eq!(refused.as_deref(), Some("500"));
        let refused = command(&mut engine, "writes").unwrap().error;
        assert_eq!(refused.as_deref(), Some("50"));
    }
    assert_eq!(host.asked.lock().unwrap().len(), 2 * (1_000 + 100));
}

#[test]
fn it_can_be_stopped_from_outside() {
    let stop = Stop::default();
    let mut engine = stoppable(&Notebook::default(), stop.clone());
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        stop.stop();
    });
    assert_eq!(command(&mut engine, "loop"), Err(Failure::Stopped));
}
