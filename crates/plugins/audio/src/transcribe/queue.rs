//! As transcrições pedidas, uma de cada vez no app inteiro. O texto só entra na
//! nota no fim, numa edição; se algo para no meio, o que já saiu fica guardado
//! até a pessoa decidir.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::app;
use scriba_shell::editor::Anchor;
use scriba_shell::i18n::language;
use scriba_shell::workspace::fs::FsError;
use scriba_shell::workspace::panels::VaultMode;
use scriba_shell::workspace::{Attached, Place, Workspace, insert_below_on_disk};

use super::chunks::append;
use super::client::{Running, Transcriber};
use super::library::{Library, State};
use super::models::Model;
use super::worker::{Event, Failure, Job};

/// As línguas que os modelos conhecem.
pub const LANGUAGES: [&str; 14] = [
    "pt", "en", "es", "fr", "de", "it", "nl", "pl", "el", "ar", "zh", "ja", "ko", "vi",
];

/// A língua do áudio: a escolhida, ou a do app.
pub fn spoken(cx: &App) -> &'static str {
    let id = app::settings(cx).audio.transcription.language.as_deref();
    let found = LANGUAGES.into_iter().find(|code| Some(*code) == id);
    found.unwrap_or_else(|| language().code().split('-').next().unwrap_or("en"))
}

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

    /// Onde o texto entra.
    pub fn place(&self) -> Place<'_> {
        Place {
            vault: &self.vault,
            mode: self.mode,
            note: &self.note,
            anchor: self.anchor.as_ref(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Espera a vez, ou o modelo acabar de chegar.
    Waiting,
    /// O modelo está indo para a memória.
    Loading,
    Hearing,
    /// Parou no meio; sem a falha, foi a pessoa que cancelou.
    Stopped(Option<Failure>),
}

pub struct Ticket {
    pub request: Request,
    pub model: &'static Model,
    pub stage: Stage,
    /// Até onde o áudio já foi ouvido.
    pub heard: Duration,
    pub total: Duration,
    /// O que já saiu.
    pub text: String,
    /// O modelo está sendo baixado por causa deste pedido.
    fetching: bool,
    /// Distingue este pedido de outro do mesmo áudio.
    id: u64,
    /// O processo; soltar encerra.
    process: Option<Box<dyn Send>>,
}

impl Ticket {
    fn is_active(&self) -> bool {
        matches!(self.stage, Stage::Loading | Stage::Hearing)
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
}

/// Como uma transcrição acabou, para avisar.
pub enum Outcome {
    /// O texto entrou na nota.
    Placed(Attached),
    /// Ninguém fala no áudio.
    Silent,
    /// A nota não pôde receber o texto, que vem junto.
    Refused(FsError, String),
}

/// Avisa como o pedido acabou, na janela em que ele foi feito.
pub type Tell = fn(&Ticket, Outcome, &mut App);

pub struct Queue {
    transcriber: Arc<dyn Transcriber>,
    library: Entity<Library>,
    tickets: Vec<Ticket>,
    last: u64,
    tell: Tell,
    _library: Subscription,
}

impl Queue {
    pub fn new(
        transcriber: Arc<dyn Transcriber>,
        library: Entity<Library>,
        tell: Tell,
        cx: &mut Context<Self>,
    ) -> Self {
        // O modelo que alguém espera pode ter chegado, e o tocador mostra quanto
        // falta.
        let watch = cx.observe(&library, |this, _, cx| {
            if this.waiting() > 0 {
                cx.notify();
            }
            this.advance(cx);
        });
        Self {
            transcriber,
            library,
            tickets: Vec::new(),
            last: 0,
            tell,
            _library: watch,
        }
    }

    /// O pedido de `audio`, se há.
    pub fn of(&self, audio: &Path) -> Option<&Ticket> {
        self.tickets.iter().find(|one| one.request.audio == audio)
    }

    /// O que está sendo transcrito agora.
    pub fn active(&self) -> Option<&Ticket> {
        self.tickets.iter().find(|one| one.is_active())
    }

    /// Quantos esperam a vez.
    pub fn waiting(&self) -> usize {
        let waiting = |one: &&Ticket| one.stage == Stage::Waiting;
        self.tickets.iter().filter(waiting).count()
    }

    /// Quem está na frente de `audio`, se ele espera a vez.
    pub fn before(&self, audio: &Path) -> Option<&Ticket> {
        let waiting = |one: &Ticket| one.stage == Stage::Waiting;
        let at = self.position(audio)?;
        let ahead = self.tickets[..at].iter().rev().find(|one| waiting(one));
        ahead.or_else(|| self.active())
    }

    /// Se algum pedido ainda vai usar `model`.
    pub fn needs(&self, model: &Model) -> bool {
        let uses = |one: &Ticket| one.model.id == model.id;
        let done = |one: &Ticket| matches!(one.stage, Stage::Stopped(_));
        self.tickets.iter().any(|one| uses(one) && !done(one))
    }

    /// Se há texto que ainda não entrou na nota.
    pub fn has_text(&self) -> bool {
        self.tickets.iter().any(|one| !one.text.is_empty())
    }

    /// Um pedido que se perderia ao fechar: em andamento, ou parado no meio com
    /// texto por decidir.
    pub fn unsaved(&self) -> Option<&Ticket> {
        let lost = |one: &&Ticket| one.is_active() || !one.text.is_empty();
        self.tickets.iter().find(lost)
    }

    fn changed(&self, cx: &mut Context<Self>) {
        cx.notify();
        // A barra de status de todas as janelas mostra a transcrição.
        cx.refresh_windows();
    }

    /// Põe `request` no fim da fila, para o `model` transcrever; se falta
    /// baixá-lo, baixa. Um áudio já pedido não entra de novo.
    pub fn push(&mut self, request: Request, model: &'static Model, cx: &mut Context<Self>) {
        if self.of(&request.audio).is_some() {
            return;
        }
        self.last += 1;
        let audio = request.audio.clone();
        self.tickets.push(Ticket {
            request,
            model,
            stage: Stage::Waiting,
            fetching: false,
            heard: Duration::ZERO,
            total: Duration::ZERO,
            text: String::new(),
            id: self.last,
            process: None,
        });
        self.fetch(&audio, cx);
        self.changed(cx);
        self.advance(cx);
    }

    /// Baixa o modelo que `audio` espera, ou continua de onde parou.
    pub fn fetch(&mut self, audio: &Path, cx: &mut Context<Self>) {
        let Some(at) = self.position(audio) else {
            return;
        };
        let ticket = &mut self.tickets[at];
        let model = ticket.model;
        if let State::Missing { .. } | State::Failed(_) = self.library.read(cx).state(model) {
            ticket.fetching = true;
            self.library
                .update(cx, |library, cx| library.download(model, cx));
        }
    }

    /// Começa o próximo, se nada está em andamento. Quem espera um modelo que
    /// ainda não chegou deixa passar os outros.
    fn advance(&mut self, cx: &mut Context<Self>) {
        if self.active().is_some() {
            return;
        }
        let library = self.library.read(cx);
        let next = self.tickets.iter_mut().find_map(|one| {
            let waiting = one.stage == Stage::Waiting;
            let model = waiting.then(|| library.file(one.model)).flatten()?;
            Some((one, model))
        });
        let Some((ticket, model)) = next else {
            return;
        };
        ticket.stage = Stage::Loading;
        let job = Job {
            audio: ticket.request.audio.clone(),
            model,
            language: spoken(cx).to_owned(),
            clean: app::settings(cx).audio.transcription.clean,
        };
        let id = ticket.id;
        let transcriber = self.transcriber.clone();
        // Abrir um processo pode demorar com um antivírus no caminho.
        let started = cx
            .background_executor()
            .spawn(async move { transcriber.start(&job) });
        cx.spawn(async move |this, cx| {
            let Ok(Running { events, process }) = started.await else {
                let lost = Event::Failed(Failure::Lost);
                let _ = this.update(cx, |this, cx| this.heard(id, lost, cx));
                return;
            };
            let held = this.update(cx, |this, _| {
                // Cancelado enquanto abria: o processo é solto aqui.
                let ticket = this.tickets.iter_mut().find(|one| one.id == id);
                let ticket = ticket.filter(|one| one.is_active());
                ticket
                    .map(|ticket| ticket.process = Some(process))
                    .is_some()
            });
            if !held.unwrap_or(false) {
                return;
            }
            while let Ok(event) = events.recv().await {
                if this
                    .update(cx, |this, cx| this.heard(id, event, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        self.changed(cx);
    }

    /// O que o processo do pedido `id` contou.
    fn heard(&mut self, id: u64, event: Event, cx: &mut Context<Self>) {
        let Some(at) = self.tickets.iter().position(|one| one.id == id) else {
            return;
        };
        let ticket = &mut self.tickets[at];
        // Um aviso atrasado, de quem já foi cancelado.
        if !ticket.is_active() {
            return;
        }
        match event {
            Event::Loaded(total) => {
                ticket.stage = Stage::Hearing;
                ticket.total = total;
            }
            Event::Text(text, heard) => {
                append(&mut ticket.text, &text);
                ticket.heard = heard;
            }
            Event::Done => {
                let ticket = self.tickets.remove(at);
                self.finish(ticket, cx);
            }
            Event::Failed(failure) => {
                ticket.process = None;
                // O arquivo do modelo pode ter sido apagado por fora.
                if matches!(failure, Failure::Model(_)) {
                    self.library.update(cx, Library::refresh);
                }
                ticket.stage = Stage::Stopped(Some(failure));
            }
        }
        self.changed(cx);
        self.advance(cx);
    }

    /// Desiste de `audio`. O que já saiu espera a decisão da pessoa, e cancelar
    /// de novo o joga fora; o modelo que vinha só por causa dele para de baixar.
    pub fn cancel(&mut self, audio: &Path, cx: &mut Context<Self>) {
        let Some(at) = self.position(audio) else {
            return;
        };
        let ticket = &mut self.tickets[at];
        // Devolver a memória do modelo leva um instante: fora da interface.
        let process = ticket.process.take();
        let end = cx.background_executor().spawn(async move { drop(process) });
        end.detach();
        if ticket.is_active() && !ticket.text.is_empty() {
            ticket.stage = Stage::Stopped(None);
        } else {
            let gone = self.tickets.remove(at);
            if gone.fetching && !self.needs(gone.model) {
                self.library.read(cx).cancel(gone.model);
            }
        }
        self.changed(cx);
        self.advance(cx);
    }

    /// Transcreve de novo, do começo, o que parou.
    pub fn retry(&mut self, audio: &Path, cx: &mut Context<Self>) {
        let Some(at) = self.position(audio) else {
            return;
        };
        let ticket = &mut self.tickets[at];
        if matches!(ticket.stage, Stage::Stopped(_)) {
            ticket.stage = Stage::Waiting;
            ticket.text.clear();
            ticket.heard = Duration::ZERO;
            self.fetch(audio, cx);
            self.changed(cx);
            self.advance(cx);
        }
    }

    /// Põe na nota o que saiu antes de parar.
    pub fn keep(&mut self, audio: &Path, cx: &mut Context<Self>) {
        if let Some(at) = self.position(audio) {
            let ticket = self.tickets.remove(at);
            self.finish(ticket, cx);
            self.changed(cx);
            self.advance(cx);
        }
    }

    /// Põe nas notas o que já saiu de cada um, para em seguida encerrar tudo.
    pub fn keep_all(&mut self, cx: &mut Context<Self>) {
        let all = std::mem::take(&mut self.tickets);
        for ticket in all.into_iter().filter(|one| !one.text.is_empty()) {
            self.finish(ticket, cx);
        }
        self.changed(cx);
    }

    /// Encerra tudo: o plugin foi desligado, ou o app vai fechar.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.tickets.is_empty() {
            self.tickets.clear();
            self.changed(cx);
        }
    }

    fn position(&self, audio: &Path) -> Option<usize> {
        let same = |one: &Ticket| one.request.audio == audio;
        self.tickets.iter().position(same)
    }

    /// Leva o texto para a nota e avisa, com a fila já livre.
    fn finish(&self, ticket: Ticket, cx: &mut Context<Self>) {
        let tell = self.tell;
        // Quem pede pode estar com a janela em uso.
        cx.defer(move |cx| {
            let outcome = if ticket.text.is_empty() {
                Outcome::Silent
            } else {
                match put(&ticket, cx) {
                    Ok(attached) => Outcome::Placed(attached),
                    Err(error) => Outcome::Refused(error, ticket.text.clone()),
                }
            };
            tell(&ticket, outcome, cx);
        });
    }
}

/// O texto na nota, pela janela dela ou, se fechou, direto no disco.
fn put(ticket: &Ticket, cx: &mut App) -> Result<Attached, FsError> {
    let request = &ticket.request;
    let place = request.place();
    let in_window = request.window.update(cx, |_, window, cx| {
        let insert = |workspace: &mut Workspace, cx: &mut Context<Workspace>| {
            workspace.insert_below(&place, &request.file, &ticket.text, window, cx)
        };
        request.workspace.update(cx, insert).ok()
    });
    match in_window.ok().flatten() {
        Some(attached) => attached,
        None => insert_below_on_disk(&place, &request.file, &ticket.text),
    }
}
