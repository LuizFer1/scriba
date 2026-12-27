//! Notas de áudio: grava o microfone para um WAV temporário, que sobrevive a
//! uma queda, e depois o compacta em FLAC. Toca um áudio de cada vez, em
//! qualquer velocidade.

pub mod flac;
mod input;
mod output;
pub mod pending;
mod player;
mod recorder;
mod resample;
mod stretch;
mod wav;

pub use input::{Input, InputError, Microphone, Stream};
pub use output::{Output, Sink, Speakers};
pub use player::{PlayError, Playback, Player, duration};
pub use recorder::{RecordError, Recorder, Status};

#[cfg(test)]
mod tests;
