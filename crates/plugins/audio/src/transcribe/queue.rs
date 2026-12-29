//! As transcrições pedidas, uma de cada vez no app inteiro. O texto só entra na
//! nota no fim, numa edição; se algo para no meio, o que já saiu fica guardado
//! até a pessoa decidir.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::app;
use scriba_shell::i18n::language;
use scriba_shell::workspace::fs::FsError;
use scriba_shell::workspace::{Attached, Workspace, insert_below_on_disk};

use super::chunks::append;
use super::client::{Running, Transcriber};
use super::library::Library;
use super::models::Model;
use super::ticket::{Request, Stage, Ticket, release};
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

/// Como uma transcrição acabou, para avisar.
pub enum Outcome {
    /// O texto entrou na nota.
    Placed(Attached),
    /// Ninguém fala no áudio.
    Silent,
    /// A nota não pôde receber o texto, que continua no pedido.
    Refused(FsError),
    /// Uma falha, ou a falta do modelo, parou no meio.
    Stopped,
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

    /// O pedido `id`, com os caminhos de agora: a nota e o áudio podem ter
    /// mudado de nome.
    pub fn request(&self, id: u64) -> Option<&Request> {
        let found = self.tickets.iter().find(|one| one.id == id);
        found.map(|one| &one.request)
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

    /// Quem está na frente de `audio`, se ele espera a vez. Quem ainda não tem o
    /// modelo deixa passar.
    pub fn before(&self, audio: &Path, library: &Library) -> Option<&Ticket> {
        let next = |one: &&Ticket| one.stage == Stage::Waiting && one.missing(library).is_none();
        let at = self.position(audio)?;
        let ahead = self.tickets[..at].iter().rev().find(next);
        ahead.or_else(|| self.active())
    }

    /// Se algum pedido ainda vai usar `model`.
    pub fn needs(&self, model: &Model) -> bool {
        self.tickets.iter().any(|one| one.needs(model))
    }

    /// Se há texto que ainda pode entrar na nota.
    pub fn has_text(&self) -> bool {
        let can = |one: &Ticket| one.has_text() && one.stage != Stage::Refused;
        self.tickets.iter().any(can)
    }

    /// Se há texto que a nota não recebeu.
    pub fn has_refused(&self) -> bool {
        let refused = |one: &Ticket| one.stage == Stage::Refused;
        self.tickets.iter().any(refused)
    }

    /// Um pedido que se perderia ao fechar: o que está em andamento, um parado
    /// no meio com texto por decidir ou, por último, um que a nota não recebeu.
    pub fn unsaved(&self) -> Option<&Ticket> {
        let lost = |one: &&Ticket| one.is_active() || one.has_text();
        let order = |one: &&Ticket| match one.stage {
            Stage::Separating | Stage::Loading | Stage::Hearing => 0,
            Stage::Waiting | Stage::Stopped(_) => 1,
            Stage::Refused => 2,
        };
        self.tickets.iter().filter(lost).min_by_key(order)
    }

    fn changed(&self, cx: &mut Context<Self>) {
        cx.notify();
        // A barra de status de todas as janelas mostra a transcrição.
        cx.refresh_windows();
    }

    /// Põe `request` no fim da fila, para o `model` transcrever, com as vozes
    /// separadas antes se `separate`; o que falta baixar, baixa. Um áudio já
    /// pedido não entra de novo.
    pub fn push(
        &mut self,
        request: Request,
        model: &'static Model,
        separate: bool,
        cx: &mut Context<Self>,
    ) {
        if self.of(&request.audio).is_some() {
            return;
        }
        self.last += 1;
        let audio = request.audio.clone();
        let mut ticket = Ticket::new(request, model, self.last);
        ticket.splitter = separate.then(|| self.library.read(cx).voices);
        self.tickets.push(ticket);
        self.fetch(&audio, cx);
        self.changed(cx);
        self.advance(cx);
    }

    /// Baixa os modelos que `audio` espera, ou continua de onde pararam.
    pub fn fetch(&mut self, audio: &Path, cx: &mut Context<Self>) {
        let Some(at) = self.position(audio) else {
            return;
        };
        let ticket = &mut self.tickets[at];
        for model in ticket.models() {
            let started = self
                .library
                .update(cx, |library, cx| library.download(model, cx));
            ticket.fetching.extend(started.then_some(model));
        }
    }

    /// Transcreve `audio` sem esperar o modelo de vozes.
    pub fn go_without_voices(&mut self, audio: &Path, cx: &mut Context<Self>) {
        let Some(at) = self.position(audio) else {
            return;
        };
        let Some(voices) = self.tickets[at].splitter.take() else {
            return;
        };
        let fetching = &mut self.tickets[at].fetching;
        let own: Vec<_> = fetching.extract_if(.., |one| *one == voices).collect();
        self.give_up(own, cx);
        self.changed(cx);
        self.advance(cx);
    }

    /// Quem baixava `models` não os quer mais: param, se ninguém mais espera.
    fn give_up(&mut self, models: Vec<&'static Model>, cx: &App) {
        for model in models {
            match self.tickets.iter_mut().find(|one| one.needs(model)) {
                Some(next) => next.fetching.push(model),
                None => self.library.read(cx).cancel(model),
            }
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
            if one.stage != Stage::Waiting || one.missing(library).is_some() {
                return None;
            }
            let model = library.file(one.model)?;
            let voices = one.splitter.and_then(|voices| library.file(voices));
            Some((one, model, voices))
        });
        let Some((ticket, model, voices)) = next else {
            return;
        };
        ticket.begin();
        let job = Job {
            audio: ticket.request.audio.clone(),
            model,
            language: spoken(cx).to_owned(),
            clean: app::settings(cx).audio.transcription.clean,
            voices,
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
            let late = this.update(cx, |this, cx| {
                let ticket = this.tickets.iter_mut().find(|one| one.id == id);
                match ticket.filter(|one| one.is_active()) {
                    Some(ticket) => ticket.process = Some(process),
                    // Cancelado enquanto abria.
                    None => release(process, cx),
                }
            });
            if late.is_err() {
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
            Event::Separating(heard, total) => {
                ticket.stage = Stage::Separating;
                (ticket.heard, ticket.total) = (heard, total);
            }
            Event::Unseparated => {
                ticket.stage = Stage::Loading;
                ticket.unseparated = true;
            }
            Event::Loaded(total) => {
                ticket.stage = Stage::Hearing;
                (ticket.heard, ticket.total) = (Duration::ZERO, total);
            }
            Event::Text(text, heard) => {
                append(&mut ticket.text, &text);
                ticket.heard = heard;
            }
            Event::Said(said) => {
                ticket.say(&said);
                ticket.heard = said.until;
            }
            Event::Done => {
                let ticket = self.tickets.remove(at);
                self.finish(ticket, place, cx);
            }
            Event::Failed(failure) => {
                let mut ticket = self.tickets.remove(at);
                self.library.update(cx, Library::refresh);
                // Sem o arquivo do modelo, que pode ter sido apagado por fora,
                // ele volta a esperar por um.
                let gone = matches!(failure, Failure::Model(_))
                    && self.library.read(cx).file(ticket.model).is_none();
                ticket.stage = match gone {
                    true => Stage::Waiting,
                    false => Stage::Stopped(Some(failure)),
                };
                self.finish(ticket, |_, _| Outcome::Stopped, cx);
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
        let fetching = std::mem::take(&mut ticket.fetching);
        ticket.end(cx);
        if ticket.is_over() || ticket.text.is_empty() {
            self.tickets.remove(at);
        } else {
            ticket.stage = Stage::Stopped(None);
        }
        self.give_up(fetching, cx);
        self.changed(cx);
        self.advance(cx);
    }

    /// Transcreve de novo, do começo, o que parou. O que já saiu fica até a
    /// tentativa nova passar dele.
    pub fn retry(&mut self, audio: &Path, cx: &mut Context<Self>) {
        let Some(at) = self.position(audio) else {
            return;
        };
        let ticket = &mut self.tickets[at];
        if matches!(ticket.stage, Stage::Stopped(_)) {
            ticket.stage = Stage::Waiting;
            self.fetch(audio, cx);
            self.changed(cx);
            self.advance(cx);
        }
    }

    /// Põe na nota o que saiu antes de parar.
    pub fn keep(&mut self, audio: &Path, cx: &mut Context<Self>) {
        if let Some(at) = self.position(audio) {
            let ticket = self.tickets.remove(at);
            self.finish(ticket, place, cx);
            self.changed(cx);
            self.advance(cx);
        }
    }

    /// Põe nas notas o que já saiu de cada um, para em seguida encerrar tudo. O
    /// que uma nota já não recebeu fica.
    pub fn keep_all(&mut self, cx: &mut Context<Self>) {
        for mut ticket in std::mem::take(&mut self.tickets) {
            ticket.end(cx);
            if ticket.stage == Stage::Refused {
                self.tickets.push(ticket);
            } else if !ticket.text.is_empty() {
                self.finish(ticket, place, cx);
            }
        }
        self.changed(cx);
    }

    /// Copia o texto que a nota não recebeu, e o pedido sai da fila.
    pub fn copy(&mut self, audio: &Path, cx: &mut Context<Self>) {
        self.copy_refused(|one| one.request.audio == audio, cx);
    }

    /// Como [`Self::copy`], com o de todos num texto só.
    pub fn copy_all(&mut self, cx: &mut Context<Self>) {
        self.copy_refused(|_| true, cx);
    }

    fn copy_refused(&mut self, which: impl Fn(&Ticket) -> bool, cx: &mut Context<Self>) {
        let refused = |one: &mut Ticket| one.stage == Stage::Refused && which(one);
        let copied = self.tickets.extract_if(.., refused);
        let texts: Vec<_> = copied.map(|one| one.text).collect();
        if !texts.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(texts.join("\n\n")));
            self.changed(cx);
        }
    }

    /// Uma nota, um áudio ou uma pasta do vault em `root` passou de `old` para
    /// `new`.
    pub fn moved(&mut self, root: &Path, old: &VaultPath, new: &VaultPath) {
        for ticket in &mut self.tickets {
            ticket.request.moved(root, old, new);
        }
    }

    /// Encerra tudo: o plugin foi desligado, ou o app vai fechar.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.tickets.is_empty() {
            for mut ticket in self.tickets.drain(..) {
                ticket.end(cx);
            }
            self.changed(cx);
        }
    }

    fn position(&self, audio: &Path) -> Option<usize> {
        let same = |one: &Ticket| one.request.audio == audio;
        self.tickets.iter().position(same)
    }

    /// Acaba com `ticket` como `end` disser e avisa. Se ainda há o que a pessoa
    /// decidir, ele volta para a fila.
    fn finish(&self, mut ticket: Ticket, end: End, cx: &mut Context<Self>) {
        ticket.end(cx);
        let (this, tell) = (cx.entity(), self.tell);
        // Com a fila livre, e a janela também: quem pede pode estar com ela em
        // uso.
        cx.defer(move |cx| {
            let outcome = end(&ticket, cx);
            if let Outcome::Refused(_) = outcome {
                ticket.stage = Stage::Refused;
            }
            let over = matches!(outcome, Outcome::Placed(_) | Outcome::Silent);
            tell(&ticket, outcome, cx);
            if !over {
                this.update(cx, |this, cx| {
                    this.tickets.push(ticket);
                    this.changed(cx);
                });
            }
        });
    }
}

/// Como um pedido acaba, com a fila livre.
type End = fn(&Ticket, &mut App) -> Outcome;

/// Leva o texto para a nota.
fn place(ticket: &Ticket, cx: &mut App) -> Outcome {
    if ticket.text.is_empty() {
        return Outcome::Silent;
    }
    match put(ticket, cx) {
        Ok(attached) => Outcome::Placed(attached),
        Err(error) => Outcome::Refused(error),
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
