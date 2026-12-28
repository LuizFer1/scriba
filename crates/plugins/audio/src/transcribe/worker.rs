//! `scriba transcribe`: transcreve um áudio num processo à parte e termina. A
//! memória do modelo volta inteira, e uma falha do motor não derruba o Scriba.
//!
//! O pedido é uma linha de JSON na entrada; cada resposta, uma linha na saída.
//! A entrada fica aberta enquanto o Scriba quiser o texto: fechou, o processo
//! acaba.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::sides::Side;
use super::sound::{Sound, time};
use super::{chunks, engine, meeting};
use crate::player::{PlayError, duration};

/// O que transcrever, e como.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub audio: PathBuf,
    pub model: PathBuf,
    /// A língua falada, como `pt`.
    pub language: String,
    /// Sem hesitações nem repetições.
    pub clean: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// O modelo está na memória, e o áudio dura isto.
    Loaded(Duration),
    /// O texto de mais um bloco, vazio se ninguém falou, e até onde ele vai.
    Text(String, Duration),
    /// Numa reunião, a fala de um lado, e até onde o áudio já foi ouvido.
    Said(Side, String, Duration),
    Done,
    Failed(Failure),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// O áudio não pôde ser lido.
    Audio(String),
    /// O modelo não pôde ser aberto.
    Model(String),
    Engine(String),
    /// Falta um recurso ao processador.
    Machine,
    /// O processo acabou sem dizer por quê, ou nem começou.
    Lost,
}

/// Quem ouve um bloco de som e devolve o texto.
pub trait Engine {
    fn hear(&mut self, sound: &[f32]) -> Result<String, Failure>;
}

impl From<PlayError> for Failure {
    fn from(error: PlayError) -> Self {
        Self::Audio(format!("{error:?}"))
    }
}

/// O processo inteiro. Devolve o código de saída.
pub fn serve() -> u8 {
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_err() {
        return 1;
    }
    let Ok(job) = serde_json::from_str::<Job>(&line) else {
        eprintln!("scriba: este comando é do próprio Scriba");
        return 2;
    };
    // O Scriba fechou, caiu ou desistiu: ninguém mais lê o texto.
    std::thread::spawn(|| {
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        std::process::exit(0);
    });
    let mut out = io::stdout().lock();
    u8::from(run(&job, engine::load, &mut |event| tell(&mut out, &event)).is_err())
}

fn tell(out: &mut impl Write, event: &Event) -> io::Result<()> {
    let line = serde_json::to_string(event)?;
    writeln!(out, "{line}")?;
    out.flush()
}

/// Lê as respostas de um processo até ele acabar.
pub(crate) fn listen(out: impl BufRead, mut heard: impl FnMut(Event)) {
    let mut ended = false;
    for line in out.lines().map_while(Result::ok) {
        // O motor também pode escrever na saída.
        if let Ok(event) = serde_json::from_str::<Event>(&line) {
            ended = matches!(event, Event::Done | Event::Failed(_));
            heard(event);
        }
    }
    if !ended {
        heard(Event::Failed(Failure::Lost));
    }
}

/// Quem ouve o que se conta. Falha se não há mais ninguém.
pub type Listener<'a> = &'a mut dyn FnMut(Event) -> io::Result<()>;

type Loaded = Result<Box<dyn Engine>, Failure>;

/// Transcreve `job` com o motor de `load`, contando a `tell` como vai. Só falha
/// se ninguém ouve.
pub fn run(job: &Job, load: impl FnOnce(&Job) -> Loaded, tell: Listener) -> io::Result<()> {
    let end = match transcribe(job, load, tell) {
        Ok(()) => Event::Done,
        Err(Stop::Failed(failure)) => Event::Failed(failure),
        Err(Stop::Unheard(error)) => return Err(error),
    };
    tell(end)
}

pub enum Stop {
    Failed(Failure),
    Unheard(io::Error),
}

impl<F: Into<Failure>> From<F> for Stop {
    fn from(failure: F) -> Self {
        Self::Failed(failure.into())
    }
}

fn transcribe(job: &Job, load: impl FnOnce(&Job) -> Loaded, tell: Listener) -> Result<(), Stop> {
    // O áudio antes do modelo: um arquivo estragado responde na hora.
    let mut sound = Sound::open(&job.audio)?;
    let total = duration(&job.audio)?;
    let pieces = match sound.is_meeting() {
        true => Some(meeting::find(&mut sound)?),
        false => None,
    };
    let mut engine = load(job)?;
    tell(Event::Loaded(total)).map_err(Stop::Unheard)?;
    match pieces {
        Some(pieces) => {
            let again = Sound::open(&job.audio)?;
            meeting::hear(again, &pieces, total, engine.as_mut(), tell)
        }
        None => hear(sound, engine.as_mut(), tell),
    }
}

/// Um áudio comum, do começo ao fim, em blocos.
fn hear(mut sound: Sound, engine: &mut dyn Engine, tell: Listener) -> Result<(), Stop> {
    let (mut held, mut done) = (Vec::new(), 0);
    loop {
        // Um a mais que o bloco mais longo, para saber se o áudio continua.
        while !sound.ended && held.len() <= chunks::LONGEST {
            sound.read(std::slice::from_mut(&mut held))?;
        }
        if held.is_empty() {
            return Ok(());
        }
        let cut = chunks::cut(&held);
        let text = if chunks::is_silent(&held[..cut]) {
            String::new()
        } else {
            chunks::without_loops(&engine.hear(&held[..cut])?)
        };
        held.drain(..cut);
        done += cut;
        tell(Event::Text(text, time(done))).map_err(Stop::Unheard)?;
    }
}
