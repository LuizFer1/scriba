//! Os pedidos de um plugin que dependem das notas: a porta, na thread dele, e a
//! resposta, na janela.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use gpui_kit::{App, AsyncApp, Context, Task, Window};
use scriba_community::Host;
use scriba_core::vault::{ExcludedFolders, VaultPath};
use scriba_features::time::daily_note;
use scriba_plugin_api::{Answer, Error, ErrorKind, Request, Result};
use scriba_shell::views::host;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::clock::now;
use scriba_shell::workspace::fs::{FsError, VaultFs};
use scriba_shell::workspace::store::VaultStore;
use serde_json::{Value, json};

use crate::notices;
use crate::service::{change, quietly};
use crate::undo::{self, Change};

/// Um pedido por plugin a cada quadro: um plugin afoito não trava a janela.
const FRAME: Duration = Duration::from_millis(16);

/// Um pedido à espera da janela.
pub(crate) struct Ask {
    request: Request,
    until: Instant,
    reply: mpsc::Sender<Answer>,
}

/// Leva à janela os pedidos de um plugin.
pub(crate) struct Door {
    asks: Sender<Ask>,
    /// Quando o próximo pedido pode ir.
    next: Instant,
}

impl Door {
    pub(crate) fn new(asks: Sender<Ask>) -> Self {
        let next = Instant::now();
        Self { asks, next }
    }
}

impl Host for Door {
    fn answer(&mut self, request: Request, until: Instant) -> Answer {
        thread::sleep(self.next.saturating_duration_since(Instant::now()));
        let (reply, answer) = mpsc::channel();
        let ask = Ask {
            request,
            until,
            reply,
        };
        // Sem a janela, `reply` já saiu e a espera acaba na hora.
        self.asks.try_send(ask).ok();
        let answer = answer.recv_timeout(until.saturating_duration_since(Instant::now()));
        self.next = Instant::now() + FRAME;
        answer.unwrap_or_else(|_| Answer::Error(Error::from("no answer")))
    }
}

/// Responde aos pedidos de `plugin` enquanto a tarefa existir.
pub(crate) fn serve(plugin: String, asks: Receiver<Ask>, cx: &App) -> Task<()> {
    cx.spawn(async move |cx| {
        while let Ok(ask) = asks.recv().await {
            indexed(cx).await;
            // Quem já desistiu de esperar não pode ter o pedido cumprido.
            if Instant::now() < ask.until {
                let result = cx.update(|cx| answer(&plugin, ask.request, cx));
                let answer = result.map_or_else(Answer::Error, Answer::Ok);
                ask.reply.send(answer).ok();
            }
        }
    })
}

/// Espera a primeira leitura do vault: antes dela, faltariam notas.
async fn indexed(cx: &mut AsyncApp) {
    let (tell, ready) = async_channel::bounded(1);
    let _waiting = cx.update(|cx| {
        let workspace = host::workspace(cx)?.upgrade()?;
        let workspace = workspace.read(cx);
        let index = workspace.index().clone();
        if workspace.fs(cx).is_none() || index.read(cx).is_ready() {
            return None;
        }
        Some(cx.observe(&index, move |index, cx| {
            if index.read(cx).is_ready() {
                tell.try_send(()).ok();
            }
        }))
    });
    // Sem o que esperar, `tell` já saiu.
    ready.recv().await.ok();
}

fn answer(plugin: &str, request: Request, cx: &mut App) -> Result<Value> {
    if request == Request::Refresh {
        change(cx, |community, cx| community.refresh(plugin, cx));
        return Ok(Value::Null);
    }
    let run = |workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
        let fs = workspace.fs(cx).ok_or(FsError::NotFound).map_err(refusal)?;
        let mut notes = Notes {
            plugin,
            fs,
            workspace,
            window,
            cx,
        };
        let (value, change) = notes.answer(request)?;
        Ok((value, change, notes.fs.root().to_owned()))
    };
    let done = quietly(cx, |cx| host::with_workspace(cx, run));
    let (value, change, root) = done.unwrap_or_else(|| Err(Error::from("no window")))?;
    if let Some(change) = change {
        undo::record(plugin, root, change, cx);
    }
    Ok(value)
}

/// Se um plugin pode saber desta nota: nem oculta, nem de pasta excluída.
pub(crate) fn is_visible(path: &VaultPath, store: &VaultStore) -> bool {
    let excluded = ExcludedFolders::new(&store.config().excluded_folders);
    path.is_note() && !path.is_hidden() && !excluded.contains(path)
}

fn refusal(error: FsError) -> Error {
    let kind = match error {
        FsError::Exists | FsError::Conflict => ErrorKind::Conflict,
        FsError::NotFound => ErrorKind::NotFound,
        _ => ErrorKind::Invalid,
    };
    Error::new(kind, format!("{error:?}"))
}

fn denied() -> Error {
    Error::new(ErrorKind::Denied, "")
}

/// A busca roda na janela, e cada termo percorre todas as notas.
const LONGEST_QUERY: usize = 256;

/// O valor da resposta e o que mudou numa nota que a pessoa não tem aberta.
type Done = (Value, Option<Change>);

struct Notes<'a, 'b> {
    plugin: &'a str,
    fs: VaultFs,
    workspace: &'a mut Workspace,
    window: &'a mut Window,
    cx: &'a mut Context<'b, Workspace>,
}

impl Notes<'_, '_> {
    fn answer(&mut self, request: Request) -> Result<Done> {
        match request {
            Request::NotesList => Ok((self.list(), None)),
            Request::NotesRead { path } => {
                let path = self.known(&path)?;
                Ok((self.read(&path)?.into(), None))
            }
            Request::NotesSearch { query, .. } if query.len() > LONGEST_QUERY => {
                Err(Error::new(ErrorKind::TooLarge, ""))
            }
            Request::NotesSearch { query, limit } => Ok((self.search(&query, limit), None)),
            Request::NotesCreate { path, text } => {
                let path = VaultPath::new(&path).map_err(|error| error.to_string())?;
                let path = self.free(&path)?;
                self.create(&path, &text)
            }
            Request::NotesEdit { path, before, text } => self.edit(&path, before, &text),
            Request::NotesTrash { path } => self.trash(&path),
            Request::NotesDaily { create } => self.daily(create),
            Request::Open { path } => {
                let path = self.known(&path)?;
                self.workspace.open_note(&path, false, self.window, self.cx);
                Ok((Value::Null, None))
            }
            Request::Notice { text } => {
                notices::say(self.plugin, &text, self.window, self.cx);
                Ok((Value::Null, None))
            }
            _ => Err(Error::new(ErrorKind::Unsupported, "")),
        }
    }

    fn is_visible(&self, path: &VaultPath) -> bool {
        is_visible(path, self.workspace.store().read(self.cx))
    }

    /// A nota de `path`, escrito como na lista: qualquer outro jeito de dizer o
    /// mesmo arquivo contornaria as pastas excluídas.
    fn known(&self, path: &str) -> Result<VaultPath> {
        let index = self.workspace.index().read(self.cx);
        VaultPath::new(path)
            .ok()
            .filter(|known| known.as_str() == path && self.is_visible(known))
            .filter(|known| index.data().meta(known).is_some())
            .ok_or_else(|| Error::new(ErrorKind::NotFound, ""))
    }

    /// Onde uma nota nova ficaria de verdade, se um plugin pode chegar lá.
    fn free(&self, path: &VaultPath) -> Result<VaultPath> {
        let real = self.fs.vault().real_path(path).map_err(|_| denied())?;
        let visible = self.is_visible(path) && self.is_visible(&real);
        visible.then_some(real).ok_or_else(denied)
    }

    fn list(&self) -> Value {
        let index = self.workspace.index().read(self.cx);
        let data = index.data();
        let store = self.workspace.store().read(self.cx);
        let excluded = ExcludedFolders::new(&store.config().excluded_folders);
        let mut notes: Vec<&str> = data
            .files()
            .filter(|path| path.is_note() && !path.is_hidden() && !excluded.contains(path))
            .map(VaultPath::as_str)
            .collect();
        notes.sort_unstable();
        json!(notes)
    }

    fn search(&self, query: &str, limit: u32) -> Value {
        let index = self.workspace.index().read(self.cx);
        let keep = |path: &VaultPath| self.is_visible(path);
        let hits = index.data().search.search(query, limit as usize, keep);
        hits.iter().map(|hit| hit.path.as_str()).collect()
    }

    fn read(&self, path: &VaultPath) -> Result<String> {
        self.workspace.read_note(path, self.cx).map_err(refusal)
    }

    fn create(&mut self, path: &VaultPath, text: &str) -> Result<Done> {
        let created = self.workspace.create_note(path, text, self.cx);
        let path = created.map_err(refusal)?;
        let value = path.as_str().into();
        let after = self.read(&path).ok();
        let before = None;
        Ok((
            value,
            Some(Change {
                path,
                before,
                after,
            }),
        ))
    }

    fn edit(&mut self, path: &str, before: String, text: &str) -> Result<Done> {
        let path = self.known(path)?;
        if self.read(&path)? != before {
            return Err(refusal(FsError::Conflict));
        }
        let open = self.workspace.open_notes().contains(&path);
        self.workspace
            .edit_note(&path, |_| text.to_owned(), self.window, self.cx)
            .map_err(refusal)?;
        // Numa nota aberta, quem desfaz é o Ctrl+Z.
        let change = (!open).then(|| Change {
            after: self.read(&path).ok(),
            before: Some(before),
            path,
        });
        Ok((Value::Null, change))
    }

    fn trash(&mut self, path: &str) -> Result<Done> {
        let path = self.known(path)?;
        let before = Some(self.read(&path)?);
        if !self.workspace.delete(&path, self.window, self.cx) {
            return Err(refusal(FsError::Io));
        }
        let after = None;
        Ok((
            Value::Null,
            Some(Change {
                path,
                before,
                after,
            }),
        ))
    }

    fn daily(&mut self, create: bool) -> Result<Done> {
        if self.workspace.vault().read(self.cx).mode.is_standalone() {
            return Err("no vault, only a file".into());
        }
        let config = self.workspace.store().read(self.cx).config().clone();
        let template = |path: &VaultPath| Some(self.fs.read(path).ok()?.content);
        let plan = daily_note(&config, now(), template)
            .map_err(|_| Error::from("the name of the daily note is not valid"))?;
        let path = self.free(&plan.path)?;
        if create && self.fs.read(&path).is_err() {
            return self.create(&path, &plan.content);
        }
        Ok((path.as_str().into(), None))
    }
}
