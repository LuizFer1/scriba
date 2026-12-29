//! Modelos pequenos, um servidor que só entrega o que o teste deixa, e quem
//! "transcreve" o que o teste dita. Nenhum teste baixa ou abre um modelo de
//! verdade.

use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use crate::transcribe::{Body, Event, Job, Model, Running, Said, Side, Source, Transcriber};

/// Um modelo cujo arquivo é `bytes`.
pub fn model(id: &'static str, bytes: &[u8]) -> Model {
    let digest = Sha256::digest(bytes);
    let sum: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    Model {
        id,
        name: "Teste",
        license: "MIT",
        page: "https://exemplo.invalid",
        // O endereço diz de quem é, para o servidor de mentira.
        url: id,
        bytes: bytes.len() as u64,
        sha256: Box::leak(sum.into_boxed_str()),
        memory: 0,
    }
}

const LIGHT: &[u8] = &[1; 3_000_000];
const PRECISE: &[u8] = &[2; 5_000_000];

/// Dois modelos de poucos megabytes, com os nomes dos de verdade.
pub fn models() -> &'static [Model; 2] {
    Box::leak(Box::new([model("light", LIGHT), model("precise", PRECISE)]))
}

const VOICES: &[u8] = &[3; 2_000_000];

/// O que separa as vozes.
pub fn voices() -> &'static Model {
    Box::leak(Box::new(model("voices", VOICES)))
}

/// O servidor dos [`models`] e do [`voices`]. Entrega até `allowed` bytes e espera.
#[derive(Default)]
pub struct Shelf {
    pub allowed: AtomicUsize,
    /// A conexão cai em vez de esperar.
    pub broken: AtomicBool,
}

struct Slow {
    shelf: Arc<Shelf>,
    bytes: &'static [u8],
    at: usize,
}

/// O servidor, para quem baixa.
pub struct Counter(pub Arc<Shelf>);

impl Source for Counter {
    fn fetch(&self, url: &str, from: u64) -> io::Result<Body> {
        let slow = Slow {
            shelf: self.0.clone(),
            bytes: match url {
                "light" => LIGHT,
                "voices" => VOICES,
                _ => PRECISE,
            },
            at: from as usize,
        };
        Ok(Body {
            from,
            reader: Box::new(slow),
        })
    }
}

impl Read for Slow {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        loop {
            let end = self.shelf.allowed.load(Ordering::SeqCst);
            let ready = &self.bytes[self.at..end.clamp(self.at, self.bytes.len())];
            if !ready.is_empty() || self.at == self.bytes.len() {
                let count = ready.len().min(out.len());
                out[..count].copy_from_slice(&ready[..count]);
                self.at += count;
                return Ok(count);
            }
            if self.shelf.broken.load(Ordering::SeqCst) {
                return Err(io::ErrorKind::ConnectionReset.into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Quem transcreve o que o teste dita.
#[derive(Default)]
pub struct Typist {
    started: Mutex<Vec<Dictated>>,
}

/// Uma transcrição de mentira em andamento.
#[derive(Clone)]
pub struct Dictated {
    pub job: Job,
    send: async_channel::Sender<Event>,
    alive: Arc<AtomicBool>,
}

struct Killed(Arc<AtomicBool>);

impl Drop for Killed {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl Typist {
    /// As que já começaram, na ordem.
    pub fn started(&self) -> Vec<Dictated> {
        self.started.lock().unwrap().clone()
    }
}

impl Dictated {
    /// Conta `event` ao app.
    pub fn say(&self, event: Event) {
        // Depois de cancelar, ninguém mais ouve.
        let _ = self.send.send_blocking(event);
    }

    /// `text`, com o áudio ouvido até `at` segundos.
    pub fn hears(&self, text: &str, at: u64) {
        self.say(Event::Text(text.to_owned(), Duration::from_secs(at)));
    }

    /// Como [`Self::hears`], numa reunião: `text` é de `side`, num parágrafo que
    /// começa em `from` segundos.
    pub fn hears_from(&self, side: Side, text: &str, from: u64, until: u64) {
        self.say(Event::Said(Said {
            side,
            from: Duration::from_secs(from),
            text: text.to_owned(),
            until: Duration::from_secs(until),
        }));
    }

    /// O processo ainda não foi encerrado.
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }
}

impl Transcriber for Typist {
    fn start(&self, job: &Job) -> io::Result<Running> {
        let (send, events) = async_channel::unbounded();
        let alive = Arc::new(AtomicBool::new(true));
        self.started.lock().unwrap().push(Dictated {
            job: job.clone(),
            send,
            alive: alive.clone(),
        });
        Ok(Running {
            events,
            process: Box::new(Killed(alive)),
        })
    }
}
