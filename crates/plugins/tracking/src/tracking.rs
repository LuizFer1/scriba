//! Cronômetro por tarefa (D16). A sessão em andamento fica em
//! `.scriba/time/`, com um sinal de vida periódico; as encerradas vão para o
//! registro do mês.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Task as Job, Window};
use jiff::Zoned;
use jiff::civil::{Date, date};
use scriba_features::tasks::parse_note;
use scriba_features::time::Stamp;
use scriba_features::time::timelog::{
    RunningSession, Session, append_session, clear_running, load_running, read_range, save_running,
};

use crate::unfinished::ask_unfinished;
use crate::{tracking_indicator, tracking_task_action};
use scriba_plugin_tasks::edit::{self, TaskKey};
use scriba_plugin_tasks::task_facts;
use scriba_plugin_tasks::task_panel::labels::split_tags;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command_after;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::{Question, Registrar};
use scriba_shell::ui::notice::{notice, warn};
use scriba_shell::ui::time::spoken_duration;
use scriba_shell::views::host::{self, TrayEntry};
use scriba_shell::views::runtime::{self, Service};
use scriba_shell::views::vault_scan;
use scriba_shell::workspace::Workspace;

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

/// O cronômetro por tarefa do aplicativo.
struct Shared(Entity<Tracker>);

impl Global for Shared {}

pub fn shared(cx: &App) -> Entity<Tracker> {
    cx.global::<Shared>().0.clone()
}

/// O serviço do cronômetro por tarefa e o indicador dele.
pub(crate) fn register(cx: &mut Registrar) {
    let tracker = cx.new(|_| Tracker::default());
    cx.observe(&tracker, |_, cx| runtime::timing_changed(cx))
        .detach();
    cx.set_global(Shared(tracker));
    runtime::register_service(
        cx,
        Service {
            vault_changed: |root, cx| {
                let tracker = shared(cx);
                let root = root.map(Path::to_path_buf);
                let now = host::now(cx);
                tracker.update(cx, |tracker, cx| tracker.set_root(root, &now, cx));
                if tracker.read(cx).unfinished().is_some() {
                    cx.defer(ask_unfinished);
                }
            },
            tick: |now, heartbeat, cx| {
                shared(cx).update(cx, |tracker, cx| {
                    if heartbeat {
                        tracker.heartbeat(now);
                    }
                    cx.notify();
                });
            },
            running: |cx| shared(cx).read(cx).running().is_some(),
            received: |cx| {
                let today = host::today(cx);
                shared(cx).update(cx, |tracker, cx| tracker.reload(today, cx));
            },
            quit: |cx| {
                let now = host::now(cx);
                shared(cx).update(cx, |tracker, _| tracker.heartbeat(&now));
            },
            off: |cx| {
                let now = host::now(cx);
                // A falha já vai para o log, e a sessão que ficou no disco é
                // perguntada ao religar.
                shared(cx).update(cx, |tracker, cx| tracker.stop(&now, cx).ok());
            },
            ..Service::IDLE
        },
    );
    register_tray(cx);
    tracking_task_action::register(cx);
    tracking_indicator::register(cx);
}

pub(crate) fn register_commands(cx: &mut Registrar) {
    // Antes de "abrir calendário", que já está registrado.
    register_command_after(
        cx,
        "tasks.open",
        Command::new(
            "time.toggle",
            "time.cmd.toggle",
            &["ctrl-shift-s"],
            toggle_at_cursor,
        ),
    );
}

/// A descrição de uma tarefa pelo `id`, sem as tags, como no relatório.
pub fn task_title(cx: &App, id: &str) -> Option<String> {
    let scan = vault_scan::shared(cx);
    task_facts::tasks(scan.read(cx))
        .find(|task| task.fields.id.as_deref() == Some(id))
        .map(|task| split_tags(&task.description, &task.tags).0)
}

/// Como o título de uma sessão se mostra: o `id` enquanto a leitura não acha a
/// tarefa.
pub fn shown_title(cx: &App, task: Option<&str>) -> String {
    task.map_or_else(
        || t("report.none.task").to_string(),
        |id| task_title(cx, id).unwrap_or_else(|| id.to_owned()),
    )
}

/// Na bandeja, a tarefa que está correndo, para parar.
fn register_tray(cx: &mut Registrar) {
    host::register_tray_entry(
        cx,
        TrayEntry {
            id: "time.stop_task",
            order: 10,
            label: |cx| {
                let tracker = shared(cx);
                let running = tracker.read(cx).running()?;
                let title = shown_title(cx, running.task.as_deref());
                Some((tf("time.tray.stop_task", &[("task", &title)]), true))
            },
            run: |cx| {
                host::with_workspace(cx, |_, window, cx| stop_tracking(window, cx));
            },
            tooltip: |_| None,
        },
    );
}

/// Com o cronômetro correndo, desligar o plugin pergunta antes.
pub(crate) fn ask_before_off(cx: &App) -> Option<Question> {
    let tracker = shared(cx);
    let tracker = tracker.read(cx);
    let task = shown_title(cx, tracker.running()?.task.as_deref());
    let time = spoken_duration(tracker.elapsed(&host::now(cx)));
    Some(Question {
        title: t("time.off.title"),
        text: tf("time.off.text", &[("task", &task), ("time", &time)]),
        ok: t("time.off.ok"),
        strong: Some(task.into()),
        other: None,
    })
}

/// Começa a contar na tarefa, dando a ela um `id` se ainda não tem.
pub fn start_tracking(
    workspace: &mut Workspace,
    key: &TaskKey,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let tracker = shared(cx);
    // Antes de mexer na nota: não dar `id` se não for contar.
    if tracker.read(cx).unfinished().is_some() {
        notice(window, cx, "time.error.unfinished");
        return;
    }
    match edit::ensure_id(workspace, key, window, cx) {
        Ok((id, key)) => {
            let now = host::now(cx);
            let note = Some(key.path.as_str().to_owned());
            if let Err(error) = tracker.update(cx, |tracker, cx| tracker.start(id, note, &now, cx))
            {
                notice(window, cx, error.key());
            }
        }
        Err(error) => notice(window, cx, error.key()),
    }
}

pub fn stop_tracking(window: &mut Window, cx: &mut App) {
    let tracker = shared(cx);
    let now = host::now(cx);
    if let Err(error) = tracker.update(cx, |tracker, cx| tracker.stop(&now, cx)) {
        notice(window, cx, error.key());
    }
}

/// Liga ou desliga o cronômetro na tarefa da linha do cursor.
fn toggle_at_cursor(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let found = workspace.active_path().and_then(|path| {
        let editor = workspace.active_editor(cx)?;
        let editor = editor.read(cx);
        let text = editor.text();
        let cursor = editor.cursor().min(text.len());
        let line = text.as_bytes()[..cursor]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count()
            + 1;
        let task = parse_note(Path::new(path.as_str()), text)
            .into_iter()
            .find(|task| task.line == line)?;
        Some((
            TaskKey {
                path,
                line,
                raw: task.raw,
            },
            task.fields.id,
        ))
    });
    let running = shared(cx).read(cx).running_task().map(str::to_owned);
    match found {
        Some((key, id)) if running.is_none() || id != running => {
            start_tracking(workspace, &key, window, cx);
        }
        _ if running.is_some() => stop_tracking(window, cx),
        _ => warn(window, cx, "time.error.no_task"),
    }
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
