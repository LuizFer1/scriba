//! Transforma o áudio em texto neste computador, com um modelo que a pessoa
//! baixa. Quem transcreve é outro processo ([`worker`]); este cuida do
//! download, da fila e da nota.

mod chunks;
mod client;
mod download;
mod engine;
mod machine;
mod models;
mod sound;
mod worker;

pub use chunks::append;
pub use client::{COMMAND, Process, Running, Transcriber};
pub use download::{Body, DownloadError, Source, Step, Store};
pub use machine::{can_transcribe, free_memory};
pub use models::{LIGHT, MODELS, Model, PRECISE};
pub use worker::{Engine, Event, Failure, Job, run, serve};

#[cfg(test)]
pub(crate) use chunks::{LONGEST, RATE, cut, is_silent, without_loops};
#[cfg(test)]
pub(crate) use worker::listen;
