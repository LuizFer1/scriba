//! A transcrição no app: um conjunto só de modelos e uma fila só, criados no
//! primeiro uso.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;
use scriba_shell::settings::local_dir;

use super::client::{Process, Transcriber};
use super::download::Store;
use super::library::Library;
use super::machine::{can_transcribe, free_memory};
use super::models::{MODELS, Model};
use super::queue::{Queue, Tell};
use crate::blocks::system_devices;

/// Com que se transcreve.
#[derive(Clone)]
pub struct Tools {
    pub store: Store,
    pub models: &'static [Model; 2],
    pub transcriber: Arc<dyn Transcriber>,
    /// Se o processador tem o que o motor usa.
    pub able: bool,
    /// Quanta memória está livre agora.
    pub free_memory: fn() -> Option<u64>,
}

impl Global for Tools {}

impl Tools {
    /// Os modelos na pasta de dados, e o próprio Scriba como quem transcreve.
    fn system() -> Option<Self> {
        let program: PathBuf = std::env::current_exe().ok()?;
        Some(Self {
            store: Store::system(local_dir().join("models")),
            models: &MODELS,
            transcriber: Arc::new(Process::new(program)),
            able: can_transcribe(),
            free_memory,
        })
    }
}

/// Transcreve com `tools`, no lugar do que é do sistema.
pub fn install_transcriber(tools: Tools, cx: &mut App) {
    cx.set_global(tools);
}

#[derive(Clone)]
pub struct Desk {
    pub library: Entity<Library>,
    pub queue: Entity<Queue>,
    pub able: bool,
    pub free_memory: fn() -> Option<u64>,
}

impl Global for Desk {}

impl Desk {
    /// O do app; `tell` avisa o fim de cada transcrição. `None` num teste que
    /// não instalou nada.
    pub fn shared(tell: Tell, cx: &mut App) -> Option<Self> {
        if let Some(desk) = Self::opened(cx) {
            return Some(desk);
        }
        let tools = match cx.try_global::<Tools>() {
            Some(tools) => tools.clone(),
            None if system_devices() => Tools::system()?,
            None => return None,
        };
        let library = cx.new(|_| Library::new(tools.store, tools.models));
        let queue = cx.new(|cx| Queue::new(tools.transcriber, library.clone(), tell, cx));
        let desk = Self {
            library,
            queue,
            able: tools.able,
            free_memory: tools.free_memory,
        };
        cx.set_global(desk.clone());
        Some(desk)
    }

    /// O do app, se alguém já o usou.
    pub fn opened(cx: &App) -> Option<Self> {
        cx.try_global::<Self>().cloned()
    }

    /// Encerra tudo: o plugin foi desligado, ou o app vai fechar. O que já veio
    /// de um download fica para a próxima vez.
    pub fn close(cx: &mut App) {
        let Some(desk) = Self::opened(cx) else {
            return;
        };
        desk.queue.update(cx, Queue::clear);
        desk.library.read(cx).cancel_all();
    }
}
