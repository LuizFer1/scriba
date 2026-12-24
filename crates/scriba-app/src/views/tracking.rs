//! Cronômetro por tarefa (D16). A sessão em andamento fica em
//! `.scriba/time/`, com um sinal de vida periódico; as encerradas vão para o
//! registro do mês.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::{AppContext as _, Context, Task as Job};
use jiff::Zoned;
use jiff::civil::{Date, date};
use scriba_features::time::Stamp;
use scriba_features::time::timelog::{
    RunningSession, Session, append_session, clear_running, load_running, read_range, save_running,
};

/// Antes disto não há registro do Scriba.
const FIRST_DAY: Date = date(2000, 1, 1);

/// O que fazer com uma sessão que ficou aberta da última vez.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resume {
    Continue,
    /// Encerra no último sinal de vida.
    Close,
    Discard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackError {
    NoVault,
    /// Há uma sessão antiga esperando decisão.
    Unfinished,
    /// O registro não pôde ser lido ou gravado.
    File,
}

impl TrackError {
    /// Chave da mensagem em `locales/`.
    pub fn key(self) -> &'static str {
        match self {
            Self::NoVault => "time.error.no_vault",
            Self::Unfinished => "time.error.unfinished",
            Self::File => "time.error.file",
        }
    }
}

#[derive(Default)]
pub struct Tracker {
    root: Option<PathBuf>,
    running: Option<RunningSession>,
    unfinished: Option<RunningSession>,
    /// O arquivo da sessão em andamento não pôde ser lido: não o sobrescrever.
    unreadable: bool,
    totals: HashMap<String, i64>,
    /// Muda quando o registro muda; quem o mostra relê.
    revision: u64,
    job: Option<Job<()>>,
}

fn seconds(session: &Session) -> i64 {
    session.end.seconds_since(session.start).max(0)
}

fn log(error: impl std::fmt::Display) -> TrackError {
    eprintln!("scriba: registro de tempo: {error}");
    TrackError::File
}

impl Tracker {
    /// Troca de vault. A sessão em andamento fica gravada no vault antigo.
    pub fn set_root(&mut self, root: Option<PathBuf>, now: &Zoned, cx: &mut Context<Self>) {
        self.heartbeat(now);
        *self = Self {
            root,
            revision: self.revision + 1,
            ..Self::default()
        };
        if let Some(root) = &self.root {
            match load_running(root) {
                Ok(running) => self.unfinished = running,
                Err(error) => {
                    log(error);
                    self.unreadable = true;
                }
            }
        }
        self.reload(now.date(), cx);
        cx.notify();
    }

    /// Soma de novo o registro inteiro, fora da thread da interface.
    pub fn reload(&mut self, today: Date, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let work = cx.background_spawn(async move {
            let mut totals = HashMap::new();
            match read_range(&root, FIRST_DAY, today) {
                Ok(sessions) => {
                    for session in sessions {
                        let spent = seconds(&session);
                        if let Some(task) = session.task {
                            *totals.entry(task).or_insert(0) += spent;
                        }
                    }
                }
                Err(error) => {
                    log(error);
                }
            }
            totals
        });
        self.job = Some(cx.spawn(async move |this, cx| {
            let totals = work.await;
            this.update(cx, |this, cx| {
                this.totals = totals;
                this.revision += 1;
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn running(&self) -> Option<&RunningSession> {
        self.running.as_ref()
    }

    pub fn running_task(&self) -> Option<&str> {
        self.running.as_ref()?.task.as_deref()
    }

    pub fn unfinished(&self) -> Option<&RunningSession> {
        self.unfinished.as_ref()
    }

    /// Tempo da sessão em andamento.
    pub fn elapsed(&self, now: &Zoned) -> i64 {
        self.running.as_ref().map_or(0, |running| {
            Stamp::from_zoned(now).seconds_since(running.start).max(0)
        })
    }

    /// Tempo registrado numa tarefa, sem a sessão em andamento.
    pub fn total(&self, task: &str) -> i64 {
        self.totals.get(task).copied().unwrap_or(0)
    }

    /// Começa a contar; a sessão anterior, se houver, é encerrada antes.
    pub fn start(
        &mut self,
        task: String,
        note: Option<String>,
        now: &Zoned,
        cx: &mut Context<Self>,
    ) -> Result<(), TrackError> {
        let root = self.root.clone().ok_or(TrackError::NoVault)?;
        if self.unfinished.is_some() {
            return Err(TrackError::Unfinished);
        }
        if self.unreadable {
            return Err(TrackError::File);
        }
        if self.running_task() == Some(task.as_str()) {
            return Ok(());
        }
        self.stop(now, cx)?;
        let mut running = RunningSession::start(Stamp::from_zoned(now), Some(task));
        running.note = note;
        save_running(&root, &running).map_err(log)?;
        self.running = Some(running);
        cx.notify();
        Ok(())
    }

    pub fn stop(&mut self, now: &Zoned, cx: &mut Context<Self>) -> Result<(), TrackError> {
        let Some(running) = &self.running else {
            return Ok(());
        };
        let session = running.close(Stamp::from_zoned(now));
        self.record(session)?;
        self.running = None;
        cx.notify();
        Ok(())
    }

    pub fn resolve(
        &mut self,
        choice: Resume,
        now: &Zoned,
        cx: &mut Context<Self>,
    ) -> Result<(), TrackError> {
        let Some(old) = self.unfinished.clone() else {
            return Ok(());
        };
        let root = self.root.clone().ok_or(TrackError::NoVault)?;
        match choice {
            Resume::Continue => {
                let mut running = old;
                running.heartbeat(Stamp::from_zoned(now));
                save_running(&root, &running).map_err(log)?;
                self.running = Some(running);
            }
            Resume::Close => self.record(old.close(old.last_alive))?,
            Resume::Discard => clear_running(&root).map_err(log)?,
        }
        self.unfinished = None;
        cx.notify();
        Ok(())
    }

    /// Grava no registro e só então esquece a sessão em andamento.
    fn record(&mut self, session: Session) -> Result<(), TrackError> {
        let root = self.root.clone().ok_or(TrackError::NoVault)?;
        append_session(&root, &session).map_err(log)?;
        if let Some(task) = &session.task {
            *self.totals.entry(task.clone()).or_insert(0) += seconds(&session);
        }
        self.revision += 1;
        clear_running(&root).map_err(log)
    }

    pub fn heartbeat(&mut self, now: &Zoned) {
        if let (Some(root), Some(running)) = (&self.root, &mut self.running) {
            running.heartbeat(Stamp::from_zoned(now));
            if let Err(error) = save_running(root, running) {
                log(error);
            }
        }
    }
}
