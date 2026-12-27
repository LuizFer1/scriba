//! A saída de som de mentira dos testes, também dos testes do app: guarda o
//! que recebe e "toca" só o que o teste deixa.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::{Output, Sink};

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
