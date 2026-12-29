//! Um pedido de transcrição: o áudio, a nota que recebe o texto, e até onde ele
//! já foi ouvido.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::editor::Anchor;
use scriba_shell::i18n::{t, tf};
use scriba_shell::workspace::panels::VaultMode;
use scriba_shell::workspace::{Place, Workspace};

use super::library::{Library, State};
use super::models::Model;
use super::sides::Side;
use super::worker::{Failure, Said};
use crate::labels::time;

/// Um áudio a transcrever, e a nota que o recebe.
#[derive(Clone)]
pub struct Request {
    pub audio: PathBuf,
    /// O mesmo arquivo, no vault.
    pub file: VaultPath,
    pub vault: PathBuf,
    pub mode: VaultMode,
    pub note: VaultPath,
    /// Onde a linha do áudio acaba, na nota aberta.
    pub anchor: Option<Anchor>,
    pub window: AnyWindowHandle,
    pub workspace: WeakEntity<Workspace>,
}

impl Request {
    /// O áudio `file` da nota na aba `tab`, embutido numa linha que acaba em
    /// `ends`. `None` se a aba já não mostra uma nota.
    pub fn new(
        workspace: &Workspace,
        tab: u64,
        (file, ends): (&VaultPath, usize),
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> Option<Self> {
        let note = workspace.tab(tab)?.note()?;
        let fs = workspace.fs(cx)?;
        let editor = note.view.read(cx).editor().clone();
        Some(Self {
            audio: fs.absolute(file).ok()?,
            file: file.clone(),
            vault: fs.root().to_owned(),
            mode: workspace.vault().read(cx).mode,
            note: note.path.clone(),
            anchor: Some(editor.update(cx, |editor, _| editor.anchor_at(ends))),
            window: window.window_handle(),
            workspace: cx.weak_entity(),
        })
    }

    /// Se a nota ainda está no vault.
    pub fn has_note(&self) -> bool {
        self.vault.join(self.note.as_str()).is_file()
    }

    /// Onde o texto entra.
    pub fn place(&self) -> Place<'_> {
        Place {
            vault: &self.vault,
            mode: self.mode,
            note: &self.note,
            anchor: self.anchor.as_ref(),
        }
    }

    /// No vault em `root`, `old` agora é `new`: a nota e o áudio vão junto.
    pub(super) fn moved(&mut self, root: &Path, old: &VaultPath, new: &VaultPath) {
        if self.vault != root {
            return;
        }
        if let Some(note) = self.note.moved(old, new) {
            self.note = note;
        }
        if let Some(file) = self.file.moved(old, new) {
            self.audio = self.vault.clone();
            self.audio.extend(file.as_str().split('/'));
            self.file = file;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Espera a vez, ou o modelo acabar de chegar.
    Waiting,
    /// Numa reunião, o modelo de vozes ouve os participantes.
    Separating,
    /// O modelo está indo para a memória.
    Loading,
    Hearing,
    /// Parou no meio; sem a falha, foi a pessoa que cancelou.
    Stopped(Option<Failure>),
    /// Acabou, e a nota não recebeu o texto: ele só existe aqui.
    Refused,
}

pub struct Ticket {
    pub request: Request,
    pub model: &'static Model,
    /// O modelo que separa as vozes, se é para separar.
    pub splitter: Option<&'static Model>,
    pub stage: Stage,
    /// Até onde o áudio já foi ouvido, neste estágio.
    pub heard: Duration,
    pub total: Duration,
    /// O que já saiu.
    pub text: String,
    /// Numa reunião, de quem é o último parágrafo de `text`, e onde começa.
    paragraph: Option<(Side, Duration)>,
    /// As vozes não puderam ser separadas.
    pub unseparated: bool,
    /// Quantos participantes falaram, se foram separados.
    pub voices: u8,
    /// O texto da tentativa anterior e até onde ela foi, enquanto esta corre.
    earlier: Option<(String, Duration)>,
    /// Os modelos que estão sendo baixados por causa deste pedido.
    pub(super) fetching: Vec<&'static Model>,
    /// Distingue este pedido de outro do mesmo áudio.
    pub id: u64,
    /// O processo; soltar encerra.
    pub(super) process: Option<Box<dyn Send>>,
}

/// Encerra `process` fora da interface: devolver a memória do modelo leva um
/// instante.
pub(super) fn release(process: Box<dyn Send>, cx: &App) {
    let end = cx.background_executor().spawn(async move { drop(process) });
    end.detach();
}

impl Ticket {
    pub(super) fn new(request: Request, model: &'static Model, id: u64) -> Self {
        Self {
            request,
            model,
            splitter: None,
            stage: Stage::Waiting,
            heard: Duration::ZERO,
            total: Duration::ZERO,
            text: String::new(),
            paragraph: None,
            unseparated: false,
            voices: 0,
            earlier: None,
            fetching: Vec::new(),
            id,
            process: None,
        }
    }

    /// Os modelos que ele usa.
    pub fn models(&self) -> impl Iterator<Item = &'static Model> + use<> {
        [self.model].into_iter().chain(self.splitter)
    }

    /// O modelo que ainda falta chegar.
    pub fn missing(&self, library: &Library) -> Option<&'static Model> {
        let mut models = self.models();
        models.find(|model| library.state(model) != State::Ready)
    }

    /// Ainda vai usar `model`.
    pub(super) fn needs(&self, model: &Model) -> bool {
        !self.is_over() && self.models().any(|one| one.id == model.id)
    }

    pub(super) fn is_active(&self) -> bool {
        matches!(
            self.stage,
            Stage::Separating | Stage::Loading | Stage::Hearing
        )
    }

    /// Não corre nem espera a vez: só falta a pessoa decidir.
    pub(super) fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Stopped(_) | Stage::Refused)
    }

    /// Se há texto que ainda não entrou na nota.
    pub(super) fn has_text(&self) -> bool {
        !self.text.is_empty() || self.earlier.is_some()
    }

    /// De 0 a 100. Só chega a 100 quando acaba.
    pub fn percent(&self) -> u8 {
        if self.total.is_zero() {
            return 0;
        }
        let part = self.heard.as_secs_f64() / self.total.as_secs_f64();
        (part * 100.).clamp(0., 99.) as u8
    }

    /// O áudio não foi ouvido até o fim.
    pub fn is_partial(&self) -> bool {
        self.heard + Duration::from_secs(1) < self.total
    }

    /// Começa a ouvir, do início.
    pub(super) fn begin(&mut self) {
        self.stage = Stage::Loading;
        let heard = std::mem::take(&mut self.heard);
        let text = std::mem::take(&mut self.text);
        self.paragraph = None;
        (self.unseparated, self.voices) = (false, 0);
        self.earlier = (!text.is_empty()).then_some((text, heard));
    }

    /// Junta ao que já saiu o que alguém disse numa reunião. Cada parágrafo
    /// começa com o nome e a posição no áudio: `**Eu** (0:12): …`.
    pub(super) fn say(&mut self, said: &Said) {
        if said.text.is_empty() {
            return;
        }
        let paragraph = Some((said.side, said.from));
        if self.paragraph == paragraph {
            self.text.push(' ');
        } else {
            if !self.text.is_empty() {
                self.text.push_str("\n\n");
            }
            let name = match said.side {
                Side::Own => t("transcribe.side.own"),
                Side::Others => t("transcribe.side.others"),
                Side::Voice(number) => {
                    self.voices = self.voices.max(number);
                    tf("transcribe.side.voice", &[("number", &number.to_string())])
                }
            };
            let start = format!("**{name}** ({}): ", time(said.from));
            self.text.push_str(&start);
            self.paragraph = paragraph;
        }
        self.text.push_str(&said.text);
    }

    /// Para de ouvir, e fica com o texto da tentativa que foi mais longe.
    pub(super) fn end(&mut self, cx: &App) {
        if let Some(process) = self.process.take() {
            release(process, cx);
        }
        if let Some((text, heard)) = self.earlier.take()
            && (heard > self.heard || self.text.is_empty())
        {
            (self.text, self.heard) = (text, heard);
        }
    }
}
