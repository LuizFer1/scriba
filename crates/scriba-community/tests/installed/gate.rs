use std::path::Path;
use std::time::Instant;

use scriba_community::{Fetch, Gate, Host, Log, Store, WebCall};
use scriba_plugin_api::{Answer, Block, ErrorKind, Method, Now, Panel, Request, Response};
use scriba_plugin_api::{Event, Message, Source};
use serde_json::{Value, json};

/// O Scriba atrás da porta: diz que o pedido passou.
struct Passed;

impl Host for Passed {
    fn answer(&mut self, _: Request, _: Instant) -> Answer {
        Answer::Ok(json!("passou"))
    }
}

/// A internet: devolve o que foi pedido a ela.
struct Echo;

impl Fetch for Echo {
    fn fetch(&self, call: &WebCall, _: Instant) -> scriba_plugin_api::Result<Response> {
        let headers: Vec<_> = call.headers().collect();
        let body = format!("{} {headers:?} {}", call.url(), call.body());
        Ok(Response::new(200, body))
    }
}

fn gate(permissions: &[&str], file: &Path) -> (Gate, Log) {
    let granted = permissions.iter().map(|text| text.parse().unwrap());
    let log = Log::default();
    let store = Store::new(file.to_owned());
    let granted = granted.collect();
    let gate = Gate::new(
        granted,
        store,
        log.clone(),
        Box::new(Echo),
        Box::new(Passed),
    );
    (gate, log)
}

fn ask(gate: &mut Gate, request: Request) -> Result<Value, ErrorKind> {
    match gate.answer(request, Instant::now()) {
        Answer::Ok(value) => Ok(value),
        Answer::Error(error) => Err(error.kind),
    }
}

fn set(key: &str, value: Value) -> Request {
    Request::StoreSet {
        key: key.to_owned(),
        value,
    }
}

fn get(key: &str) -> Request {
    Request::StoreGet {
        key: key.to_owned(),
    }
}

fn command() -> Message {
    Message::Command { id: "x".to_owned() }
}

fn http(url: &str, headers: &[(&str, &str)], body: &str) -> Request {
    let pair = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
    Request::Http {
        method: Method::Post,
        url: url.to_owned(),
        headers: headers.iter().map(pair).collect(),
        body: body.to_owned(),
    }
}

/// Cada pedido, com o que é preciso para ele passar.
#[test]
fn each_request_needs_its_permission() {
    let path = || "a.md".to_owned();
    let text = || "x".to_owned();
    let reads = [
        Request::NotesList,
        Request::NotesRead { path: path() },
        Request::NotesSearch {
            query: text(),
            limit: 9,
        },
    ];
    let writes = [
        Request::NotesCreate {
            path: path(),
            text: text(),
        },
        Request::NotesEdit {
            path: path(),
            before: text(),
            text: text(),
        },
        Request::NotesTrash { path: path() },
        Request::NotesDaily { create: false },
    ];
    let free = [
        Request::Open { path: path() },
        Request::Notice { text: text() },
        Request::Refresh,
    ];
    let web = [http("https://x.com/", &[], "")];
    let passes = |permissions: &[&str], requests: &[Request]| -> Vec<bool> {
        let (mut gate, _) = gate(permissions, Path::new("nada"));
        gate.begin(&command());
        let mut answers = Vec::new();
        for request in requests {
            let answer = ask(&mut gate, request.clone());
            assert!(matches!(answer, Ok(_) | Err(ErrorKind::Denied)));
            answers.push(answer.is_ok());
        }
        answers.dedup();
        answers
    };
    for (permissions, may_read, may_write) in [
        (&[][..], false, false),
        (&["network:x.com"], false, false),
        (&["notes:read"], true, false),
        (&["notes:write"], true, true),
    ] {
        assert_eq!(passes(permissions, &reads), [may_read], "{permissions:?}");
        assert_eq!(passes(permissions, &writes), [may_write], "{permissions:?}");
        assert_eq!(passes(permissions, &free), [true]);
        let may_browse = permissions.contains(&"network:x.com");
        assert_eq!(passes(permissions, &web), [may_browse]);
    }
}

/// Desenhar não muda nada: abrir uma nota com um bloco não pode gravar outra.
#[test]
fn a_note_changes_only_after_something_happened() {
    let event = Event::new(Source::Block(Block::default()), "x", Value::Null);
    let saved = Message::Saved {
        path: "a.md".to_owned(),
    };
    for (message, may_write, may_open) in [
        (command(), true, true),
        (Message::Event(event), true, true),
        (saved, true, false),
        (Message::Start, true, false),
        (Message::Block(Block::default()), false, false),
        (Message::Panel(Panel::default()), false, false),
        (Message::Status, false, false),
    ] {
        let (mut gate, _) = gate(&["notes:write"], Path::new("nada"));
        gate.begin(&message);
        let path = || "a.md".to_owned();
        let trash = ask(&mut gate, Request::NotesTrash { path: path() });
        assert_eq!(trash.is_ok(), may_write, "{message:?}");
        let daily = ask(&mut gate, Request::NotesDaily { create: true });
        assert_eq!(daily.is_ok(), may_write, "{message:?}");
        assert!(ask(&mut gate, Request::NotesDaily { create: false }).is_ok());
        assert_eq!(
            ask(&mut gate, Request::Refresh).is_ok(),
            may_write,
            "{message:?}"
        );
        let open = ask(&mut gate, Request::Open { path: path() });
        assert_eq!(open.is_ok(), may_open, "{message:?}");
    }
}

#[test]
fn a_call_opens_one_note_and_gives_one_notice() {
    let (mut gate, _) = gate(&[], Path::new("nada"));
    let open = || Request::Open {
        path: "a.md".to_owned(),
    };
    let notice = || Request::Notice {
        text: "oi".to_owned(),
    };
    for _ in 0..2 {
        gate.begin(&command());
        assert!(ask(&mut gate, open()).is_ok());
        assert!(ask(&mut gate, notice()).is_ok());
        assert_eq!(ask(&mut gate, open()), Err(ErrorKind::Limited));
        assert_eq!(ask(&mut gate, notice()), Err(ErrorKind::Limited));
    }
}

#[test]
fn the_web_is_only_the_address_in_the_manifest() {
    let (mut gate, _) = gate(&["network:api.x.com"], Path::new("nada"));
    let mut visit = |url: &str| ask(&mut gate, http(url, &[], "")).map(|it| it["body"].clone());
    for url in ["https://api.x.com/a?b=c", "https://API.x.com:443/a?b=c"] {
        let went = visit(url).unwrap();
        assert!(went.as_str().unwrap().contains("/a?b=c "), "{went}");
    }
    for url in [
        "http://api.x.com/",
        "https://x.com/",
        "https://y.api.x.com/",
        "https://api.x.com.evil.com/",
        "https://api.x.com:8443/",
        "https://api.x.com@evil.com/",
        "https://evil.com@api.x.com/",
        "https://a:b@api.x.com/",
        "https://api.x.com./",
        "https://127.0.0.1/",
        "https://[::1]/",
        "ftp://api.x.com/",
        "file:///c:/x",
        "/api.x.com",
        "https://evil.com#@api.x.com/",
        "https://evil.com\\@api.x.com/",
    ] {
        assert!(visit(url).is_err(), "{url}");
    }
}

#[test]
fn a_web_call_has_few_headers_and_a_size() {
    let (mut gate, _) = gate(&["network:x.com"], Path::new("nada"));
    let mut send = |header: &str, value: &str, body: &str| {
        ask(&mut gate, http("https://x.com/", &[(header, value)], body))
    };
    for name in ["Accept", "accept-language", "AUTHORIZATION", "Content-Type"] {
        assert!(send(name, "x", "").is_ok(), "{name}");
    }
    for name in [
        "Host",
        "Cookie",
        "Origin",
        "X-Forwarded-For",
        "Transfer-Encoding",
        "",
    ] {
        assert_eq!(send(name, "x", ""), Err(ErrorKind::Denied), "{name}");
    }
    let split = send("Accept", "x\r\nHost: y.com", "");
    assert_eq!(split, Err(ErrorKind::Invalid));
    assert!(send("Accept", "x", &"x".repeat(1 << 20)).is_ok());
    let large = send("Accept", "x", &"x".repeat((1 << 20) + 1));
    assert_eq!(large, Err(ErrorKind::TooLarge));
}

#[test]
fn what_it_keeps_is_there_next_time() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plugin-data/prova.json");
    let (mut first, _) = gate(&[], &file);
    assert_eq!(ask(&mut first, get("a")), Ok(Value::Null));
    ask(&mut first, set("a", json!({ "x": 1 }))).unwrap();
    ask(&mut first, set("b", json!(2))).unwrap();
    ask(&mut first, set("b", Value::Null)).unwrap();
    let (mut second, _) = gate(&[], &file);
    assert_eq!(ask(&mut second, get("a")), Ok(json!({ "x": 1 })));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"a":{"x":1}}"#);
}

#[test]
fn what_it_keeps_has_a_limit() {
    let dir = tempfile::tempdir().unwrap();
    let (mut gate, _) = gate(&[], &dir.path().join("prova.json"));
    let half = json!("x".repeat(600_000));
    ask(&mut gate, set("a", half.clone())).unwrap();
    assert_eq!(ask(&mut gate, set("b", half)), Err(ErrorKind::TooLarge));
    assert_eq!(ask(&mut gate, get("b")), Ok(Value::Null));
}

#[test]
fn the_time_and_a_draw_come_from_the_system() {
    let (mut gate, _) = gate(&[], Path::new("nada"));
    let now: Now = serde_json::from_value(ask(&mut gate, Request::Now).unwrap()).unwrap();
    assert_eq!((now.date.len(), now.time.len()), (10, 8));
    assert!(now.unix_ms > 1_700_000_000_000);
    let mut draw = |bytes| ask(&mut gate, Request::Random { bytes });
    let first = draw(16).unwrap();
    assert_eq!(first.as_array().unwrap().len(), 16);
    assert_ne!(first, draw(16).unwrap());
    assert_eq!(draw(1025), Err(ErrorKind::TooLarge));
}

#[test]
fn the_log_keeps_only_the_last_lines() {
    let (mut gate, log) = gate(&[], Path::new("nada"));
    for turn in 0..510 {
        let text = format!("{turn} {}", "é".repeat(3_000));
        ask(&mut gate, Request::Log { text }).unwrap();
    }
    let lines = log.lines();
    assert_eq!(lines.len(), 500);
    assert!(lines[0].text.starts_with("10 "));
    assert_eq!(lines[0].text.chars().count(), 2_000);
}

#[test]
fn a_message_stays_in_one_line_and_errors_stand_out() {
    let log = Log::default();
    log.write("a\u{1b}[31m\nb\tc");
    log.problem("quebrou");
    let lines = log.lines();
    assert_eq!(lines[0].text, "a [31m b c");
    assert_eq!([lines[0].problem, lines[1].problem], [false, true]);
    assert_eq!(log.written(), 2);
}
