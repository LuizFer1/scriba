//! O que passa entre o Scriba e o plugin, na forma que a 1.x tem de manter.

use std::cell::RefCell;
use std::rc::Rc;

use scriba_plugin_api::{
    Answer, Block, Call, Content, Context, Error, ErrorKind, Message, Now, Part, Plugin, Reply,
    Request, Response, Result, answer, app, notes, testing,
};
use serde_json::{Value, json};

fn call(message: Value, context: Value) -> Call {
    serde_json::from_value(json!({ "message": message, "context": context })).unwrap()
}

#[derive(Default)]
struct Probe;

impl Plugin for Probe {
    fn command(&mut self, id: &str, _: &Context) -> Result<()> {
        Err(format!("sem {id}").into())
    }

    fn block(&mut self, block: &Block, context: &Context) -> Result<Content> {
        let speed = context.number("ppm").unwrap_or(1.);
        Ok(Content::text(format!("{} a {speed}", block.body)))
    }

    fn status(&mut self, _: &Context) -> Result<Option<String>> {
        Ok(Some("pronto".into()))
    }
}

#[test]
fn a_block_becomes_content() {
    let call = call(
        json!({ "type": "block", "language": "leitura", "body": "x" }),
        json!({ "options": { "ppm": 220 } }),
    );
    let reply = serde_json::to_value(answer(&mut Probe, &call)).unwrap();
    assert_eq!(
        reply,
        json!({ "content": { "parts": [{ "type": "text", "text": "x a 220", "style": "normal" }] } })
    );
}

#[test]
fn an_error_reaches_the_person_and_the_rest_stays_empty() {
    let failed = answer(
        &mut Probe,
        &call(json!({ "type": "command", "id": "a" }), json!({})),
    );
    assert_eq!(failed.error.as_deref(), Some("sem a"));
    assert_eq!(failed.content, None);
    let status = answer(&mut Probe, &call(json!({ "type": "status" }), json!({})));
    assert_eq!(status.status.as_deref(), Some("pronto"));
}

/// Um Scriba mais novo não quebra um plugin antigo.
#[test]
fn what_a_newer_scriba_says_is_ignored() {
    let newer = call(
        json!({ "type": "dream", "depth": 3 }),
        json!({ "api": "1.9", "mood": "calmo", "theme": { "dark": true, "glow": 1 } }),
    );
    assert_eq!(newer.message, Message::Unknown);
    assert!(newer.context.theme.dark);
    assert_eq!(answer(&mut Probe, &newer), Reply::default());
    let error: Error = serde_json::from_value(json!({ "kind": "bored", "detail": "x" })).unwrap();
    assert_eq!(error.kind, ErrorKind::Invalid);
}

/// Um plugin mais novo não derruba um Scriba antigo.
#[test]
fn what_a_newer_plugin_says_is_told_apart() {
    let content: Content = serde_json::from_value(json!({
        "parts": [
            { "type": "hologram", "text": "x" },
            { "type": "text", "text": "y", "style": "neon", "spin": 2 },
        ]
    }))
    .unwrap();
    assert_eq!(content.parts, [Part::Unknown, Part::text("y")]);
    let request: Request = serde_json::from_value(json!({ "ask": "notes.dream", "x": 1 })).unwrap();
    assert_eq!(request, Request::Unknown);
}

#[test]
fn an_edit_carries_what_the_plugin_read() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    let host = move |request: Request| {
        let answer = match &request {
            Request::NotesRead { .. } => Answer::Ok(json!("velho")),
            _ => Answer::Ok(Value::Null),
        };
        seen.borrow_mut()
            .push(serde_json::to_value(request).unwrap());
        answer
    };
    testing::with_host(host, || notes::edit("a.md", |text| format!("{text}!"))).unwrap();
    assert_eq!(
        *asked.borrow(),
        [
            json!({ "ask": "notes.read", "path": "a.md" }),
            json!({ "ask": "notes.edit", "path": "a.md", "before": "velho", "text": "velho!" }),
        ]
    );
}

#[test]
fn a_refusal_keeps_its_kind() {
    let host = |_| Answer::Error(Error::new(ErrorKind::Denied, "sem permissão"));
    let refused = testing::with_host(host, notes::list).unwrap_err();
    assert_eq!(refused.kind, ErrorKind::Denied);
    assert_eq!(refused.to_string(), "sem permissão");
    // Fora de um teste com Scriba, também.
    assert_eq!(notes::list().unwrap_err().kind, ErrorKind::Denied);
}

#[test]
fn a_pick_stays_below_the_limit() {
    let host = |_| Answer::Ok(json!([255, 255, 255, 255, 255, 255, 255, 254]));
    let picked = testing::with_host(host, || (app::pick(10), app::pick(0)));
    assert_eq!(picked, (Ok(4), Ok(0)));
}

#[test]
fn an_answer_with_other_fields_is_still_read() {
    let now: Now = serde_json::from_value(json!({ "date": "2026-12-29", "week": 53 })).unwrap();
    assert_eq!((now.date.as_str(), now.zone.as_str()), ("2026-12-29", ""));
    let response = json!({ "status": 200, "body": "oi", "headers": {} });
    let response: Response = serde_json::from_value(response).unwrap();
    assert_eq!(response, Response::new(200, "oi"));
}
