//! O som de um arquivo como o motor o quer: 16 kHz, aos poucos, num canal só ou,
//! numa reunião, um lado de cada vez.

use std::path::Path;
use std::time::Duration;

use rodio::Source as _;

use super::chunks::RATE;
use crate::flac::is_meeting;
use crate::player::{Audio, PlayError, guarded, open};
use crate::resample::Resampler;

/// Quadros lidos do arquivo de cada vez.
const FRAMES: usize = 4096;

pub struct Sound {
    audio: Audio,
    channels: usize,
    /// Um para cada lado; `None` se já está na taxa do motor.
    sides: Vec<Option<Resampler>>,
    pub ended: bool,
}

impl Sound {
    pub fn open(path: &Path) -> Result<Self, PlayError> {
        let audio = open(path)?;
        let from = audio.sample_rate().get() as usize;
        let channels = usize::from(audio.channels().get());
        let sides = if channels == 2 && is_meeting(path) {
            let side = || (from != RATE).then(|| Resampler::new(from, RATE));
            vec![side(), side()]
        } else {
            vec![Some(Resampler::new(from, RATE))]
        };
        Ok(Self {
            channels,
            sides,
            audio,
            ended: false,
        })
    }

    /// Uma reunião, com os dois lados separados.
    pub fn is_meeting(&self) -> bool {
        self.sides.len() == 2
    }

    /// Acrescenta mais um pouco a `out`, que tem um lugar para cada lado; no fim
    /// do arquivo, liga `ended`.
    pub fn read(&mut self, out: &mut [Vec<f32>]) -> Result<(), PlayError> {
        let samples = FRAMES * self.channels;
        let block: Vec<f32> = guarded(|| Ok(self.audio.by_ref().take(samples).collect()))?;
        if block.is_empty() {
            self.ended = true;
            for (side, out) in self.sides.iter_mut().flatten().zip(out) {
                out.extend(side.finish());
            }
            return Ok(());
        }
        // Os canais de um lado: todos ou, numa reunião, um.
        let width = self.channels / self.sides.len();
        for (at, (side, out)) in self.sides.iter_mut().zip(out).enumerate() {
            let own = at * width..(at + 1) * width;
            let mono: Vec<f32> = block
                .chunks_exact(self.channels)
                .map(|frame| frame[own.clone()].iter().sum::<f32>() / width as f32)
                .collect();
            match side {
                Some(resampler) => out.extend(resampler.push(&mono)),
                None => out.extend(mono),
            }
        }
        Ok(())
    }
}

/// `samples` do motor, em tempo.
pub fn time(samples: usize) -> Duration {
    Duration::from_secs_f64(samples as f64 / RATE as f64)
}
