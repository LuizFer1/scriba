//! O som de mentira dos testes, também dos testes do app: o microfone é um tom
//! que o teste empurra, bloco a bloco, o som do computador espera numa fila, e a
//! saída guarda o que recebe e "toca" só o que o teste deixa.

use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod computer;
mod transcription;

pub use computer::{COMPUTER_TONE, OUTPUT, OUTPUT_ID, Playing, computer};
pub use transcription::{Counter, Dictated, Shelf, Typist, model, models, voices};

use crate::{Device, Input, InputError, Output, Sink, Stream};

/// Quadros por segundo do microfone e do computador de mentira, de dois canais.
pub const RATE: u32 = 48_000;
/// Um bloco, de 10 ms.
const BLOCK: usize = RATE as usize / 100;
const TONE: f32 = 440.;

struct Broken(InputError);

/// Um microfone, ou um som do computador, que não abre, e diz por quê.
pub fn broken_input(error: InputError) -> Arc<dyn Input> {
    Arc::new(Broken(error))
}

impl Input for Broken {
    fn open(&self, _: Option<&str>) -> Result<Box<dyn Stream>, InputError> {
        Err(self.0.clone())
    }
}

/// Um tom de 440 Hz em dois canais, do quadro `from` em diante.
pub fn tone(from: usize, frames: usize) -> Vec<f32> {
    sound(TONE, from, frames)
}

/// Como [`tone`], em `pitch` Hz.
pub fn sound(pitch: f32, from: usize, frames: usize) -> Vec<f32> {
    (from..from + frames)
        .flat_map(|n| {
            let turns = f64::from(pitch) * n as f64 / f64::from(RATE);
            let sample = (2. * PI * turns.fract() as f32).sin() * 0.5;
            [sample, sample]
        })
        .collect()
}

type Block = Result<Vec<f32>, InputError>;

/// A falha que, em vez de chegar como erro, derruba a thread que grava.
const CRASH: &str = "crash";
/// A leitura que não volta, como a de um driver travado.
const STALL: &str = "stall";

/// O nome do microfone de mentira que se pode fixar.
pub const DEVICE: &str = "Microfone USB";
/// O identificador dele, que é o que se guarda.
pub const DEVICE_ID: &str = "alsa:plughw:CARD=USB,DEV=0";

/// O identificador com que o aparelho foi aberto.
type Asked = Arc<Mutex<Option<String>>>;

/// Os microfones ligados.
type Plugged = Arc<Mutex<Vec<Device>>>;

struct Fake(Mutex<Option<FakeStream>>, Asked, Plugged);

/// O que o teste empurra, a tantos quadros por segundo.
struct FakeStream(Receiver<Block>, u32);

/// O lado do teste de um microfone de mentira.
pub struct Feed(SyncSender<Block>, Asked, Plugged);

fn device(id: &str, name: &str) -> Device {
    Device {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

/// Um microfone que abre uma vez e ouve o que o teste empurrar.
pub fn microphone() -> (Arc<dyn Input>, Feed) {
    microphone_at(RATE)
}

/// Como [`microphone`], a `rate` quadros por segundo.
pub fn microphone_at(rate: u32) -> (Arc<dyn Input>, Feed) {
    let (send, blocks) = sync_channel(0);
    let asked = Asked::default();
    let plugged = Arc::new(Mutex::new(vec![device(DEVICE_ID, DEVICE)]));
    let stream = FakeStream(blocks, rate);
    let fake = Fake(Mutex::new(Some(stream)), asked.clone(), plugged.clone());
    (Arc::new(fake), Feed(send, asked, plugged))
}

impl Feed {
    /// Qual microfone foi pedido; `None` é o do sistema.
    pub fn asked(&self) -> Option<String> {
        self.1.lock().unwrap().clone()
    }

    /// Liga mais um microfone no computador.
    pub fn plug(&self, id: &str, name: &str) {
        self.2.lock().unwrap().push(device(id, name));
    }

    /// Entrega o bloco e só volta depois de ele ter sido tratado: a fila não
    /// guarda nada. O primeiro envio vazio pode ir na mesma leitura do bloco, que
    /// leva tudo o que houver; o segundo espera a próxima.
    pub fn push(&self, block: Vec<f32>) {
        self.0.send(Ok(block)).unwrap();
        for _ in 0..2 {
            // A gravação pode ter acabado com este bloco.
            let _ = self.0.send(Ok(Vec::new()));
        }
    }

    /// `seconds` de tom, em blocos de 10 ms, a partir do quadro `from`.
    pub fn play(&self, from: usize, seconds: f32) -> usize {
        let end = from + (seconds * RATE as f32) as usize;
        for at in (from..end).step_by(BLOCK) {
            self.push(tone(at, BLOCK.min(end - at)));
        }
        end
    }

    pub fn fail(&self, error: InputError) {
        self.0.send(Err(error)).unwrap();
    }

    /// A leitura trava até o `Feed` ser solto.
    pub fn stall(&self) {
        self.fail(InputError::Other(STALL.into()));
    }

    /// Como num pânico do driver: a gravação acaba sem se despedir.
    pub fn crash(&self) {
        self.fail(InputError::Other(CRASH.into()));
    }
}

impl Input for Fake {
    fn open(&self, device: Option<&str>) -> Result<Box<dyn Stream>, InputError> {
        *self.1.lock().unwrap() = device.map(str::to_owned);
        let stream = self.0.lock().unwrap().take().ok_or(InputError::NoDevice)?;
        Ok(Box::new(stream))
    }

    fn devices(&self) -> Vec<Device> {
        self.2.lock().unwrap().clone()
    }
}

impl Stream for FakeStream {
    fn rate(&self) -> u32 {
        self.1
    }

    fn channels(&self) -> u16 {
        2
    }

    fn read(&mut self, wait: Duration) -> Result<Vec<f32>, InputError> {
        match self.0.recv_timeout(wait) {
            Ok(Err(InputError::Other(error))) if error == CRASH => panic!("{CRASH}"),
            Ok(Err(InputError::Other(error))) if error == STALL => {
                while self.0.recv().is_ok() {}
                Err(InputError::Lost)
            }
            Ok(block) => block,
            Err(RecvTimeoutError::Timeout) => Ok(Vec::new()),
            Err(RecvTimeoutError::Disconnected) => Err(InputError::Lost),
        }
    }
}

/// O que uma saída aberta recebeu.
#[derive(Clone, Default)]
pub struct Tape {
    pub rate: u32,
    pub channels: u16,
    pub sound: Vec<f32>,
    pub open: bool,
}

impl Tape {
    pub fn seconds(&self) -> f64 {
        self.sound.len() as f64 / f64::from(self.channels) / f64::from(self.rate)
    }
}

#[derive(Default)]
pub struct Deck {
    pub tapes: Mutex<Vec<Tape>>,
    /// Quadros que cada saída pode tocar.
    pub allowed: AtomicU64,
    pub broken: AtomicBool,
}

pub struct FakeOutput(pub Arc<Deck>);

struct FakeSink(Arc<Deck>, usize);

impl Output for FakeOutput {
    fn open(&self, rate: u32, channels: u16) -> Result<Box<dyn Sink>, String> {
        let mut tapes = self.0.tapes.lock().unwrap();
        tapes.push(Tape {
            rate,
            channels,
            sound: Vec::new(),
            open: true,
        });
        Ok(Box::new(FakeSink(self.0.clone(), tapes.len() - 1)))
    }
}

impl Sink for FakeSink {
    fn write(&mut self, block: Vec<f32>) {
        self.0.tapes.lock().unwrap()[self.1].sound.extend(block);
    }

    fn played(&self) -> Result<u64, String> {
        if self.0.broken.load(Ordering::SeqCst) {
            return Err("unplugged".into());
        }
        let tape = &self.0.tapes.lock().unwrap()[self.1];
        let written = tape.sound.len() as u64 / u64::from(tape.channels);
        Ok(written.min(self.0.allowed.load(Ordering::SeqCst)))
    }
}

impl Drop for FakeSink {
    fn drop(&mut self) {
        self.0.tapes.lock().unwrap()[self.1].open = false;
    }
}
