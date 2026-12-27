//! Notas de áudio: grava o microfone para um WAV temporário, que sobrevive a
//! uma queda, e depois o compacta em FLAC.

pub mod flac;
mod input;
pub mod pending;
mod recorder;
mod resample;
mod wav;

pub use input::{Input, InputError, Microphone, Stream};
pub use recorder::{RecordError, Recorder, Status};

#[cfg(test)]
mod tests;
