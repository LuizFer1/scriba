use std::sync::mpsc;
use std::time::{Duration, Instant};

use scriba_community::{Failure, Host, Limits, Worker};
use scriba_plugin_api::{Answer, Call, Context, Message, Reply, Request};
use serde_json::json;

/// Responde certo ou, se o corpo tem um `z`, roda para sempre.
const GUEST: &str = r#"(module
    (memory (export "memory") 1)
    (data (i32.const 65000) "{\"status\":\"ok\"}")
    (func (export "scriba_alloc") (param i32) (result i32) i32.const 0)
    (func (export "scriba_call") (param i32 i32) (result i64)
        (local $at i32)
        (loop $next
            (if (i32.eq (i32.load8_u (local.get $at)) (i32.const 122)) (then (loop br 0)))
            (local.set $at (i32.add (local.get $at) (i32.const 1)))
            (br_if $next (i32.lt_u (local.get $at) (local.get 1))))
        i64.const 0xfde80000000f))"#;

struct Nobody;

impl Host for Nobody {
    fn answer(&mut self, _: Request, _: Instant) -> Answer {
        Answer::Ok(json!(null))
    }
}

fn worker(wasm: Vec<u8>) -> Worker {
    let limits = Limits {
        own: Duration::from_secs(60),
        total: Duration::from_secs(60),
    };
    Worker::start(wasm, Box::new(Nobody), limits)
}

/// Os resultados de `ids`, na ordem em que chegam.
fn call(worker: &Worker, ids: &[&str]) -> mpsc::Receiver<Result<Reply, Failure>> {
    let (done, results) = mpsc::channel();
    for id in ids {
        let message = Message::Command {
            id: (*id).to_owned(),
        };
        let context = Context::default();
        let done = done.clone();
        worker.call(Call::new(message, context), move |result| {
            done.send(result).unwrap();
        });
    }
    results
}

fn next(results: &mpsc::Receiver<Result<Reply, Failure>>) -> Result<Reply, Failure> {
    results.recv_timeout(Duration::from_secs(20)).unwrap()
}

#[test]
fn calls_are_answered_from_another_thread() {
    let worker = worker(wat::parse_str(GUEST).unwrap());
    let results = call(&worker, &["a", "b"]);
    for _ in 0..2 {
        assert_eq!(next(&results).unwrap().status.as_deref(), Some("ok"));
    }
}

#[test]
fn a_file_that_does_not_load_answers_every_call() {
    let results = call(&worker(b"x".to_vec()), &["a", "b"]);
    for _ in 0..2 {
        assert!(matches!(next(&results), Err(Failure::Unfit(_))));
    }
}

/// Desligar um plugin encerra o que ele estava fazendo e o que esperava.
#[test]
fn dropping_it_ends_every_call() {
    let worker = worker(wat::parse_str(GUEST).unwrap());
    let results = call(&worker, &["z", "a"]);
    std::thread::sleep(Duration::from_millis(200));
    drop(worker);
    for _ in 0..2 {
        assert_eq!(next(&results), Err(Failure::Stopped));
    }
}
