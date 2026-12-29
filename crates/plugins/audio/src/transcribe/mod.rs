//! Transforma o áudio em texto neste computador, com um modelo que a pessoa
//! baixa. Quem transcreve é outro processo ([`worker`]); este cuida do
//! download, da fila e da nota.

mod chunks;
mod client;
mod desk;
mod download;
mod echo;
mod engine;
mod library;
mod machine;
mod meeting;
mod models;
mod queue;
mod sides;
mod sound;
mod ticket;
mod voices;
mod worker;

pub use chunks::append;
pub use client::{COMMAND, Process, Running, Transcriber};
pub use desk::{Desk, Tools, install_transcriber};
pub use download::{Body, DownloadError, Source, Step, Store};
pub use library::{Library, State, choose, separate};
pub use machine::{can_transcribe, free_memory};
pub use models::{LIGHT, MODELS, Model, PRECISE, VOICES};
pub use queue::{LANGUAGES, Outcome, Queue, Tell, spoken};
pub use sides::Side;
pub use ticket::{Request, Stage, Ticket};
pub use voices::Voiced;
pub use worker::{Engine, Event, Failure, Job, Said, Separator, SoundFeed, Stop, run, serve};

#[cfg(test)]
pub(crate) use chunks::{LONGEST, RATE, cut, is_silent, without_loops};
#[cfg(test)]
pub(crate) use echo::repeats;
#[cfg(test)]
pub(crate) use sides::{Piece, pieces};
#[cfg(test)]
pub(crate) use worker::listen;
