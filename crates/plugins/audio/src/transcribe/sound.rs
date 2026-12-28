//! O som de um arquivo como o motor o quer: um canal, 16 kHz, aos poucos.

use std::path::Path;
use std::time::Duration;

use rodio::Source as _;

use super::chunks::RATE;
use crate::player::{Audio, PlayError, guarded, open};
use crate::resample::Resampler;

/// Quadros lidos do arquivo de cada vez.
const FRAMES: usize = 4096;

pub struct Sound {
    audio: Audio,
    channels: usize,
    resampler: Resampler,
    pub ended: bool,
}

impl Sound {
    pub fn open(path: &Path) -> Result<Self, PlayError> {
        let audio = open(path)?;
        let from = audio.sample_rate().get() as usize;
        Ok(Self {
            channels: usize::from(audio.channels().get()),
            resampler: Resampler::new(from, RATE),
            audio,
            ended: false,
        })
    }

    /// Acrescenta mais um pouco a `out`; no fim do arquivo, liga `ended`.
    pub fn read(&mut self, out: &mut Vec<f32>) -> Result<(), PlayError> {
        let samples = FRAMES * self.channels;
        let block: Vec<f32> = guarded(|| Ok(self.audio.by_ref().take(samples).collect()))?;
        if block.is_empty() {
            self.ended = true;
            out.extend(self.resampler.finish());
            return Ok(());
        }
        let mono: Vec<f32> = block
            .chunks_exact(self.channels)
            .map(|frame| frame.iter().sum::<f32>() / self.channels as f32)
            .collect();
        out.extend(self.resampler.push(&mono));
        Ok(())
    }
}

/// `samples` do motor, em tempo.
pub fn time(samples: usize) -> Duration {
    Duration::from_secs_f64(samples as f64 / RATE as f64)
}
