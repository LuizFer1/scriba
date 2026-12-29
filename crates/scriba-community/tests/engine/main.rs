//! O motor: o que um plugin honesto recebe de volta e o que um abusado não
//! consegue. O abusado é `tests/guest`, em Rust; os arquivos tortos, em WAT.

#[path = "../support/mod.rs"]
mod support;

mod abuse;
mod files;
mod honest;

use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use scriba_community::{Engine, Failure, Host, Limits, Stop};
use scriba_plugin_api::{Answer, Block, Call, Context, Message, Part, Reply, Request};
use serde_json::json;

static GUEST: LazyLock<Vec<u8>> = LazyLock::new(|| support::wasm("scriba-guest-abuse"));

/// Anota o que lhe pedem e responde a tudo com o mesmo texto.
#[derive(Clone, Default)]
struct Notebook {
    asked: Arc<Mutex<Vec<Request>>>,
    slow: Duration,
}

impl Host for Notebook {
    fn answer(&mut self, request: Request, _: Instant) -> Answer {
        std::thread::sleep(self.slow);
        self.asked.lock().unwrap().push(request.clone());
        Answer::Ok(match request {
            Request::NotesRead { .. } => json!("olá"),
            Request::NotesList => json!([]),
            _ => json!(null),
        })
    }
}

/// Com tempo de sobra, para a máquina ocupada não mudar o resultado.
fn guest(host: &Notebook) -> Engine {
    stoppable(host, Stop::default())
}

fn stoppable(host: &Notebook, stop: Stop) -> Engine {
    let own = Duration::from_secs(30);
    let total = Duration::from_secs(60);
    Engine::new(&GUEST, Box::new(host.clone()), Limits { own, total }, stop).unwrap()
}

/// Para os que têm de acabar por tempo.
fn hurried(host: &Notebook) -> Engine {
    let own = Duration::from_millis(400);
    let total = Duration::from_secs(3);
    let limits = Limits { own, total };
    Engine::new(&GUEST, Box::new(host.clone()), limits, Stop::default()).unwrap()
}

fn call(message: Message) -> Call {
    Call {
        message,
        context: Context::default(),
    }
}

fn command(engine: &mut Engine, id: &str) -> Result<Reply, Failure> {
    engine.call(&call(Message::Command { id: id.to_owned() }))
}

/// O texto que o plugin devolve para um bloco.
fn block(engine: &mut Engine, body: &str) -> String {
    let reply = engine.call(&call(Message::Block(Block::new("abuso", body))));
    match reply.unwrap().content.unwrap().parts.pop() {
        Some(Part::Text { text, .. }) => text,
        other => panic!("{other:?}"),
    }
}
