//! Os modelos neste computador, um conjunto só para o app: qual está pronto,
//! qual está chegando e qual falhou.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::*;
use scriba_shell::app;

use super::download::{DownloadError, Step, Store};
use super::models::Model;

/// De quantos em quantos bytes a tela muda: ela mostra megabytes.
const SHOWN: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Quantos bytes já vieram num download que parou.
    Missing {
        received: u64,
    },
    Downloading {
        received: u64,
    },
    Checking,
    Ready,
    Failed(DownloadError),
}

/// Transcreve com `model` daqui em diante.
pub fn choose(model: &Model, cx: &mut App) {
    let id = model.id.to_owned();
    app::update_settings(cx, |settings| {
        settings.audio.transcription.model = Some(id);
    });
}

/// Separa, ou não, quem fala nas próximas reuniões.
pub fn separate(on: bool, cx: &mut App) {
    app::update_settings(cx, |settings| {
        settings.audio.transcription.separate = Some(on);
    });
}

/// O que a thread do download conta.
enum News {
    Step(Step),
    Ended(Result<(), DownloadError>),
}

pub struct Library {
    store: Store,
    /// Na ordem em que aparecem; o primeiro é o recomendado.
    pub models: &'static [Model; 2],
    /// O que separa as vozes de uma reunião.
    pub voices: &'static Model,
    states: HashMap<&'static str, State>,
    /// Como parar cada download em andamento.
    stops: HashMap<&'static str, Arc<AtomicBool>>,
    /// Os downloads que falharam no meio, até a pessoa ver.
    failed: Vec<&'static Model>,
}

impl Library {
    pub fn new(store: Store, models: &'static [Model; 2], voices: &'static Model) -> Self {
        let mut library = Self {
            store,
            models,
            voices,
            states: HashMap::new(),
            stops: HashMap::new(),
            failed: Vec::new(),
        };
        library.look();
        library
    }

    fn on_disk(&self, model: &Model) -> State {
        if model.is_ready(&self.store.folder) {
            State::Ready
        } else {
            let received = model.received(&self.store.folder);
            State::Missing { received }
        }
    }

    fn all(&self) -> impl Iterator<Item = &'static Model> + use<> {
        self.models.iter().chain([self.voices])
    }

    fn look(&mut self) {
        for model in self.all() {
            if self.stops.contains_key(model.id) {
                continue;
            }
            // Uma falha fica à vista até o modelo aparecer.
            let found = self.on_disk(model);
            let failed = matches!(self.states.get(model.id), Some(State::Failed(_)));
            if !failed || found == State::Ready {
                self.states.insert(model.id, found);
            }
        }
    }

    /// Olha de novo o que há no disco: outro Scriba pode ter mudado.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let before = self.states.clone();
        self.look();
        if before != self.states {
            cx.notify();
            cx.refresh_windows();
        }
    }

    /// O modelo que está chegando, ou cujo download falhou e ninguém viu.
    pub fn arriving(&self) -> Option<&'static Model> {
        let coming = |model: &&Model| {
            let state = self.state(model);
            matches!(state, State::Downloading { .. } | State::Checking)
        };
        let failed = || self.failed.first().copied();
        self.all().find(coming).or_else(failed)
    }

    /// A pessoa foi ver por que os downloads falharam.
    pub fn failure_seen(&mut self, cx: &mut Context<Self>) {
        self.failed.clear();
        cx.refresh_windows();
    }

    /// A pasta onde os modelos ficam.
    pub fn folder(&self) -> &Path {
        &self.store.folder
    }

    pub fn state(&self, model: &Model) -> State {
        let state = self.states.get(model.id).copied();
        state.unwrap_or(State::Missing { received: 0 })
    }

    /// O modelo escolhido, ou o recomendado.
    pub fn chosen(&self, cx: &App) -> &'static Model {
        let id = app::settings(cx).audio.transcription.model.as_deref();
        let found = self.models.iter().find(|model| Some(model.id) == id);
        found.unwrap_or(&self.models[0])
    }

    /// O arquivo de `model`, se está pronto.
    pub fn file(&self, model: &Model) -> Option<PathBuf> {
        (self.state(model) == State::Ready).then(|| model.file(&self.store.folder))
    }

    fn set(&mut self, model: &Model, state: State, cx: &mut Context<Self>) {
        self.states.insert(model.id, state);
        // A barra de status e o tocador de todas as janelas mostram.
        cx.notify();
        cx.refresh_windows();
    }

    /// Começa ou continua a baixar `model`; o que já veio é aproveitado. `false`
    /// se ele já está pronto, ou se outro pedido o está baixando.
    pub fn download(&mut self, model: &'static Model, cx: &mut Context<Self>) -> bool {
        if self.state(model) == State::Ready {
            return false;
        }
        if let Some(stop) = self.stops.get(model.id) {
            // Cancelado há um instante, ele ainda não parou: segue.
            return stop.swap(false, Ordering::Relaxed);
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.stops.insert(model.id, stop.clone());
        self.failed.retain(|failed| failed.id != model.id);
        let received = model.received(&self.store.folder);
        self.set(model, State::Downloading { received }, cx);

        let (send, news) = async_channel::unbounded();
        let store = self.store.clone();
        // Leva minutos: numa thread própria, para não ocupar as do app.
        let started = std::thread::Builder::new()
            .name("scriba-download".into())
            .spawn(move || {
                let mut shown = None;
                let ended = store.download(model, &stop, &mut |step| {
                    let mark = match step {
                        Step::Received(bytes) => Some(bytes / SHOWN),
                        Step::Checking => None,
                    };
                    if mark.is_none() || mark != shown {
                        shown = mark;
                        let _ = send.send_blocking(News::Step(step));
                    }
                });
                let _ = send.send_blocking(News::Ended(ended));
            });
        if let Err(error) = started {
            self.heard(model, News::Ended(Err(error.into())), cx);
            return true;
        }
        cx.spawn(async move |this, cx| {
            while let Ok(news) = news.recv().await {
                let told = this.update(cx, |this, cx| this.heard(model, news, cx));
                if told.is_err() {
                    return;
                }
            }
        })
        .detach();
        true
    }

    fn heard(&mut self, model: &'static Model, news: News, cx: &mut Context<Self>) {
        let state = match news {
            News::Step(Step::Received(received)) => State::Downloading { received },
            News::Step(Step::Checking) => State::Checking,
            News::Ended(ended) => {
                self.stops.remove(model.id);
                match ended {
                    Ok(()) | Err(DownloadError::Stopped) => self.on_disk(model),
                    Err(error) => {
                        // Os outros são ditos na hora do clique.
                        let halfway = matches!(
                            error,
                            DownloadError::Interrupted
                                | DownloadError::Damaged
                                | DownloadError::Disk(_)
                        );
                        self.failed.extend(halfway.then_some(model));
                        State::Failed(error)
                    }
                }
            }
        };
        self.set(model, state, cx);
    }

    /// Para de baixar `model`. O que já veio fica para a próxima vez.
    pub fn cancel(&self, model: &Model) {
        if let Some(stop) = self.stops.get(model.id) {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Para todos, quando o plugin é desligado.
    pub fn cancel_all(&self) {
        for stop in self.stops.values() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Apaga `model` do computador. Se era o escolhido e o outro está pronto, o
    /// escolhido passa a ser o outro.
    pub fn remove(&mut self, model: &'static Model, cx: &mut Context<Self>) -> io::Result<()> {
        let removed = model.remove(&self.store.folder);
        let state = self.on_disk(model);
        self.set(model, state, cx);
        let other = self.models.iter().find(|other| other.id != model.id);
        if let Some(other) = other
            && self.chosen(cx) == model
            && self.state(model) != State::Ready
            && self.state(other) == State::Ready
        {
            choose(other, cx);
        }
        removed
    }
}
