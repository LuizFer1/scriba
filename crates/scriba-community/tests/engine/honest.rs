use std::time::Duration;

use super::*;

#[test]
fn it_starts_once_and_keeps_its_memory() {
    let mut engine = guest(&Notebook::default());
    assert_eq!(block(&mut engine, ""), "1 1");
    assert_eq!(block(&mut engine, ""), "1 2");
    engine.call(&call(Message::Start)).unwrap();
    assert_eq!(block(&mut engine, ""), "2 3");
}

#[test]
fn a_first_call_that_is_a_start_starts_it_only_once() {
    let mut engine = guest(&Notebook::default());
    engine.call(&call(Message::Start)).unwrap();
    assert_eq!(block(&mut engine, ""), "1 1");
}

#[test]
fn a_request_reaches_the_host_and_the_answer_comes_back() {
    let host = Notebook::default();
    let reply = command(&mut guest(&host), "read").unwrap();
    assert_eq!(reply.error.as_deref(), Some("olá"));
    let read = Request::NotesRead {
        path: "a.md".to_owned(),
    };
    assert_eq!(*host.asked.lock().unwrap(), [Request::NotesList, read]);
}

/// Esperar a rede não gasta o tempo do plugin.
#[test]
fn waiting_for_the_host_does_not_count() {
    let host = Notebook {
        slow: Duration::from_millis(600),
        ..Notebook::default()
    };
    let mut engine = hurried(&host);
    assert_eq!(
        command(&mut engine, "read").unwrap().error.as_deref(),
        Some("olá")
    );
}

/// A memória do plugin não cresce de chamada em chamada.
#[test]
fn ten_thousand_calls_are_as_good_as_one() {
    let mut engine = guest(&Notebook::default());
    let body = "x".repeat(60_000);
    for turn in 0..1_000 {
        assert_eq!(block(&mut engine, &body).len(), body.len(), "{turn}");
    }
    for _ in 0..9_000 {
        block(&mut engine, "curto");
    }
    assert_eq!(block(&mut engine, ""), "1 10001");
}
