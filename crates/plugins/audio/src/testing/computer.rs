//! O computador de mentira: as saídas ligadas nele e o que cada uma toca.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Asked, BLOCK, Block, Feed, RATE, device, sound, tone};
use crate::{Device, Input, InputError, Stream};

/// O que o computador toca, em Hz.
pub const COMPUTER_TONE: f32 = 1_000.;

/// O nome da saída de mentira do sistema, que também se pode fixar.
pub const OUTPUT: &str = "Fone USB";
/// O identificador dela.
pub const OUTPUT_ID: &str = "wasapi:fone";

type Queue = Arc<Mutex<VecDeque<Block>>>;

/// Uma saída ligada no computador e o que ela toca.
struct Speaker {
    device: Device,
    queue: Queue,
    /// Por que ela não abre.
    refuses: Option<InputError>,
    /// O que outra toca enquanto esta abre.
    meanwhile: Option<(Queue, Vec<f32>)>,
}

/// As saídas do computador; a primeira é a do sistema.
type Speakers = Arc<Mutex<Vec<Speaker>>>;

struct Computer(Speakers, Asked);

struct Loopback(Queue);

/// O lado do teste de uma saída do computador de mentira.
#[derive(Clone)]
pub struct Playing {
    speakers: Speakers,
    id: String,
    queue: Queue,
    asked: Asked,
}

/// Um computador com uma saída só. Como a de verdade, ela não entrega nada
/// enquanto nada toca.
pub fn computer() -> (Arc<dyn Input>, Playing) {
    let (speakers, asked) = (Speakers::default(), Asked::default());
    let playing = Playing::plugged(&speakers, &asked, OUTPUT_ID, OUTPUT);
    (Arc::new(Computer(speakers, asked)), playing)
}

impl Playing {
    fn plugged(speakers: &Speakers, asked: &Asked, id: &str, name: &str) -> Self {
        let queue = Queue::default();
        speakers.lock().unwrap().push(Speaker {
            device: device(id, name),
            queue: queue.clone(),
            refuses: None,
            meanwhile: None,
        });
        Self {
            speakers: speakers.clone(),
            id: id.to_owned(),
            queue,
            asked: asked.clone(),
        }
    }

    /// Liga mais uma saída no mesmo computador.
    pub fn plug(&self, id: &str, name: &str) -> Self {
        Self::plugged(&self.speakers, &self.asked, id, name)
    }

    /// A saída continua ligada, mas não abre; com `None`, volta a abrir.
    pub fn refuse(&self, error: Option<InputError>) {
        self.change(|speaker| speaker.refuses = error);
    }

    /// Ela demora a abrir: enquanto isso, `other` toca `block`.
    pub fn open_during(&self, other: &Self, block: Vec<f32>) {
        self.change(|speaker| speaker.meanwhile = Some((other.queue.clone(), block)));
    }

    fn change(&self, change: impl FnOnce(&mut Speaker)) {
        let mut speakers = self.speakers.lock().unwrap();
        let mine = speakers.iter_mut().find(|other| other.device.id == self.id);
        change(mine.unwrap());
    }

    /// A última saída pedida; `None` é a do sistema.
    pub fn asked(&self) -> Option<String> {
        self.asked.lock().unwrap().clone()
    }

    /// O bloco fica à espera da próxima leitura.
    pub fn push(&self, block: Vec<f32>) {
        self.queue.lock().unwrap().push_back(Ok(block));
    }

    /// O computador e o microfone, juntos por `seconds`, a partir do quadro
    /// `from`.
    pub fn play_with(&self, feed: &Feed, from: usize, seconds: f32) -> usize {
        let end = from + (seconds * RATE as f32) as usize;
        for at in (from..end).step_by(BLOCK) {
            let frames = BLOCK.min(end - at);
            self.push(sound(COMPUTER_TONE, at, frames));
            feed.push(tone(at, frames));
        }
        end
    }

    /// A saída some do computador.
    pub fn unplug(&self) {
        let mut speakers = self.speakers.lock().unwrap();
        speakers.retain(|other| other.device.id != self.id);
        self.queue.lock().unwrap().push_back(Err(InputError::Lost));
    }
}

impl Input for Computer {
    fn open(&self, id: Option<&str>) -> Result<Box<dyn Stream>, InputError> {
        *self.1.lock().unwrap() = id.map(str::to_owned);
        let mut speakers = self.0.lock().unwrap();
        let (found, missing) = match id {
            Some(id) => {
                let found = speakers.iter_mut().find(|speaker| speaker.device.id == id);
                (found, InputError::Unplugged)
            }
            None => (speakers.first_mut(), InputError::NoDevice),
        };
        let speaker = found.ok_or(missing)?;
        if let Some((queue, block)) = speaker.meanwhile.take() {
            queue.lock().unwrap().push_back(Ok(block));
        }
        match &speaker.refuses {
            Some(error) => Err(error.clone()),
            None => Ok(Box::new(Loopback(speaker.queue.clone()))),
        }
    }

    fn devices(&self) -> Vec<Device> {
        let speakers = self.0.lock().unwrap();
        speakers.iter().map(|other| other.device.clone()).collect()
    }
}

impl Stream for Loopback {
    fn rate(&self) -> u32 {
        RATE
    }

    fn channels(&self) -> u16 {
        2
    }

    fn read(&mut self, _: Duration) -> Result<Vec<f32>, InputError> {
        let next = self.0.lock().unwrap().pop_front();
        next.unwrap_or_else(|| Ok(Vec::new()))
    }
}
