//! A transcrição no app: um conjunto só de modelos e uma fila só, criados
//! quando a janela abre ou o plugin é ligado.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::settings::local_dir;

use super::client::{Process, Transcriber};
use super::download::Store;
use super::library::Library;
use super::machine::{can_transcribe, free_memory};
use super::models::{MODELS, Model, VOICES};
use super::queue::{Queue, Tell};
use super::ticket::Stage;
use crate::blocks::system_devices;

/// Com que se transcreve.
#[derive(Clone)]
pub struct Tools {
    pub store: Store,
    pub models: &'static [Model; 2],
    pub voices: &'static Model,
    pub transcriber: Arc<dyn Transcriber>,
    /// Se o processador tem o que o motor usa.
    pub able: bool,
    /// Quanta memória está livre agora.
    pub free_memory: fn() -> Option<u64>,
}

impl Tools {
    /// Os modelos na pasta de dados, e o próprio Scriba como quem transcreve.
    fn system() -> Option<Self> {
        let program: PathBuf = std::env::current_exe().ok()?;
        Some(Self {
            store: Store::system(local_dir().join("models")),
            models: &MODELS,
            voices: &VOICES,
            transcriber: Arc::new(Process::new(program)),
            able: can_transcribe(),
            free_memory,
        })
    }
}

/// Transcreve com `tools`; `tell` avisa o fim de cada transcrição.
pub fn install_transcriber(tools: Tools, tell: Tell, cx: &mut App) -> Desk {
    let library = cx.new(|_| Library::new(tools.store, tools.models, tools.voices));
    let queue = cx.new(|cx| Queue::new(tools.transcriber, library.clone(), tell, cx));
    let desk = Desk {
        library,
        queue,
        able: tools.able,
        free_memory: tools.free_memory,
    };
    cx.set_global(desk.clone());
    desk
}

/// O que se deixa livre na memória além do modelo.
const MARGIN: u64 = 500_000_000;

#[derive(Clone)]
pub struct Desk {
    pub library: Entity<Library>,
    pub queue: Entity<Queue>,
    pub able: bool,
    pub free_memory: fn() -> Option<u64>,
}

impl Global for Desk {}

impl Desk {
    /// Põe no app o do sistema, se ele ainda não tem um. Um teste só tem o que
    /// instalou.
    pub(crate) fn start(tell: Tell, cx: &mut App) {
        if Self::opened(cx).is_none()
            && system_devices()
            && let Some(tools) = Tools::system()
        {
            install_transcriber(tools, tell, cx);
        }
    }

    pub fn opened(cx: &App) -> Option<Self> {
        cx.try_global::<Self>().cloned()
    }

    /// Quanta memória está livre, se `model` pode não caber nela. A que a
    /// transcrição em andamento já ocupa volta antes de a vez dele chegar.
    pub(crate) fn short_of_memory(&self, model: &Model, cx: &App) -> Option<u64> {
        let active = self.queue.read(cx).active();
        let hearing = active.filter(|one| one.stage == Stage::Hearing);
        let back = hearing.map_or(0, |one| one.model.memory);
        let free = (self.free_memory)()? + back;
        (free < model.memory + MARGIN).then_some(free)
    }

    /// Uma nota, um áudio ou uma pasta do vault em `root` mudou de caminho.
    pub(crate) fn moved(root: &Path, old: &VaultPath, new: &VaultPath, cx: &mut App) {
        if let Some(desk) = Self::opened(cx) {
            desk.queue
                .update(cx, |queue, _| queue.moved(root, old, new));
        }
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
