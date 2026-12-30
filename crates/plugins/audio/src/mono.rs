//! Uma fonte num canal só, na taxa gravada.

use std::time::Duration;

use crate::input::{InputError, Stream};
use crate::resample::Resampler;

pub(crate) struct Mono {
    stream: Box<dyn Stream>,
    channels: usize,
    resampler: Option<Resampler>,
}

impl Mono {
    pub(crate) fn new(stream: Box<dyn Stream>, to: u32) -> Result<Self, InputError> {
        let (from, channels) = (stream.rate(), usize::from(stream.channels()));
        if from == 0 || channels == 0 {
            let message = format!("{channels} channels at {from} Hz");
            return Err(InputError::Other(message));
        }
        Ok(Self {
            stream,
            channels,
            resampler: (from != to).then(|| Resampler::new(from as usize, to as usize)),
        })
    }

    /// Como [`Stream::read`], já convertido.
    pub(crate) fn read(&mut self, wait: Duration) -> Result<Vec<f32>, InputError> {
        let block = self.stream.read(wait)?;
        let frames = block.chunks_exact(self.channels);
        let mono: Vec<f32> = frames
            .map(|frame| frame.iter().sum::<f32>() / self.channels as f32)
            .collect();
        Ok(match &mut self.resampler {
            Some(resampler) => resampler.push(&mono),
            None => mono,
        })
    }

    /// O fim do som, que o filtro segurava.
    pub(crate) fn finish(&mut self) -> Vec<f32> {
        let tail = self.resampler.as_mut().map(Resampler::finish);
        tail.unwrap_or_default()
    }
}
