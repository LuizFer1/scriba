//! Nenhum teste abre um aparelho de som: a entrada é um tom que o teste
//! empurra, bloco a bloco, e a saída só guarda o que recebe.

mod files;
mod input;
mod output;
mod player;
mod recorder;
mod resample;
mod stretch;

use std::f32::consts::PI;
use std::io::{self, Cursor, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{Input, InputError, Recorder, Status, Stream};

pub const RATE: u32 = 48_000;
const TONE: f32 = 440.;

/// Um tom de 440 Hz em dois canais, do quadro `from` em diante.
pub fn tone(from: usize, frames: usize) -> Vec<f32> {
    (from..from + frames)
        .flat_map(|n| {
            let sample = (2. * PI * TONE * n as f32 / RATE as f32).sin() * 0.5;
            [sample, sample]
        })
        .collect()
}

type Block = Result<Vec<f32>, InputError>;

struct Fake(Mutex<Option<Receiver<Block>>>);

struct FakeStream(Receiver<Block>);

/// O lado do teste de um microfone de mentira.
pub struct Feed(SyncSender<Block>);

impl Feed {
    /// Entrega o bloco e só volta depois de ele ter sido tratado: a fila não
    /// guarda nada, e o segundo envio espera a próxima leitura.
    pub fn push(&self, block: Vec<f32>) {
        self.0.send(Ok(block)).unwrap();
        // A gravação pode ter acabado com este bloco.
        let _ = self.0.send(Ok(Vec::new()));
    }

    /// `seconds` de tom, em blocos de 10 ms, a partir do quadro `from`.
    pub fn play(&self, from: usize, seconds: f32) -> usize {
        let block = RATE as usize / 100;
        let end = from + (seconds * RATE as f32) as usize;
        for at in (from..end).step_by(block) {
            self.push(tone(at, block.min(end - at)));
        }
        end
    }

    pub fn fail(&self, error: InputError) {
        self.0.send(Err(error)).unwrap();
    }
}

impl Input for Fake {
    fn open(&self, _: Option<&str>) -> Result<Box<dyn Stream>, InputError> {
        let blocks = self.0.lock().unwrap().take().ok_or(InputError::NoDevice)?;
        Ok(Box::new(FakeStream(blocks)))
    }
}

impl Stream for FakeStream {
    fn rate(&self) -> u32 {
        RATE
    }

    fn channels(&self) -> u16 {
        2
    }

    fn read(&mut self, wait: Duration) -> Result<Vec<f32>, InputError> {
        match self.0.recv_timeout(wait) {
            Ok(block) => block,
            Err(RecvTimeoutError::Timeout) => Ok(Vec::new()),
            Err(RecvTimeoutError::Disconnected) => Err(InputError::Lost),
        }
    }
}

pub fn start(out: impl Write + Seek + Send + 'static) -> (Recorder, Feed) {
    let (send, blocks) = sync_channel(0);
    let input = Arc::new(Fake(Mutex::new(Some(blocks))));
    (Recorder::start(input, None, out).unwrap(), Feed(send))
}

/// Os avisos até o fim, e o fim.
pub fn finish(recorder: &Recorder) -> (Vec<Status>, Duration, Option<crate::RecordError>) {
    let status = recorder.status();
    let mut progress = Vec::new();
    loop {
        match status.recv_blocking().unwrap() {
            Status::Ended { duration, error } => return (progress, duration, error),
            other => progress.push(other),
        }
    }
}

/// Um arquivo na memória, que o teste lê depois e que pode encher.
#[derive(Clone)]
pub struct Memory {
    bytes: Arc<Mutex<Cursor<Vec<u8>>>>,
    capacity: usize,
    recovers: bool,
}

impl Memory {
    pub fn new(capacity: usize) -> Self {
        Self {
            bytes: Arc::default(),
            capacity,
            recovers: false,
        }
    }

    /// Falha uma vez ao encher, e o espaço volta.
    pub fn recovering(capacity: usize) -> Self {
        Self {
            recovers: true,
            ..Self::new(capacity)
        }
    }

    pub fn contents(&self) -> Vec<u8> {
        self.bytes.lock().unwrap().get_ref().clone()
    }
}

impl Write for Memory {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut bytes = self.bytes.lock().unwrap();
        let room = self.capacity.saturating_sub(bytes.position() as usize);
        if room == 0 && !data.is_empty() {
            if self.recovers {
                self.capacity = usize::MAX;
            }
            return Err(io::ErrorKind::StorageFull.into());
        }
        bytes.write(&data[..data.len().min(room)])
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Memory {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.bytes.lock().unwrap().seek(to)
    }
}

/// As amostras e a taxa que outro decodificador lê de `path`.
pub fn decode(path: &Path) -> (Vec<f32>, u32) {
    use rodio::Source as _;
    let file = std::fs::File::open(path).unwrap();
    let decoder = rodio::Decoder::try_from(file).unwrap();
    let rate = decoder.sample_rate().get();
    assert_eq!(decoder.channels().get(), 1);
    (decoder.collect(), rate)
}

/// A frequência, pelas subidas através do zero.
pub fn frequency(samples: &[f32], rate: u32) -> f32 {
    let rises = samples.windows(2).filter(|p| p[0] < 0. && p[1] >= 0.);
    rises.count() as f32 * rate as f32 / samples.len() as f32
}

pub fn near(duration: Duration, seconds: f64) -> bool {
    (duration.as_secs_f64() - seconds).abs() < 0.01
}
