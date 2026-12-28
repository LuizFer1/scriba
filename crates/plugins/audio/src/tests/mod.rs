//! Nenhum teste abre um aparelho de som: a entrada é um tom que o teste
//! empurra, bloco a bloco, e a saída só guarda o que recebe.

mod download;
mod files;
mod input;
mod output;
mod player;
mod recorder;
mod resample;
mod stretch;
mod transcribe;
mod volume;

use std::io::{self, Cursor, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use crate::testing::{Feed, tone};
use crate::{Recorder, Status};

pub fn start(out: impl Write + Seek + Send + 'static) -> (Recorder, Feed) {
    let (input, feed) = crate::testing::microphone();
    (Recorder::start(input, None, out).unwrap(), feed)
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
