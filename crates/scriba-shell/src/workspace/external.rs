//! Pedidos de fora: o que a linha de comando e outra instância pedem para abrir.

use std::path::PathBuf;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::file_kinds::file_kinds;
use super::fs::VaultFs;
use super::index::Scope;
use super::panels::VaultMode;
use crate::i18n::{t, tf};
use crate::plugins::{Registrar, is_on};
use crate::single_instance::{Action, External};
use crate::views::runtime;

/// Uma tarefa pedida por `scriba task add` ou por `scriba://task`.
pub struct TaskToAdd {
    pub text: String,
    /// Sem nota, vai para a de [`default_note`].
    pub note: Option<String>,
    pub due: Option<String>,
    pub from_link: bool,
}

type TaskHandler = fn(&mut Workspace, TaskToAdd, &mut Window, &mut Context<Workspace>);

struct TaskRequest(&'static str, TaskHandler);

impl Global for TaskRequest {}

/// Diz quem cumpre os pedidos de tarefa; sem ninguém ligado, nada é gravado.
pub fn register_task_request(cx: &mut Registrar, handler: TaskHandler) {
    let owner = cx.owner();
    cx.set_global(TaskRequest(owner, handler));
}

type NoteFinder = fn(&mut Workspace, &mut Window, &mut Context<Workspace>) -> Option<VaultPath>;

struct DefaultNote(&'static str, NoteFinder);

impl Global for DefaultNote {}

/// Diz para que nota vai a tarefa pedida sem nota.
pub fn register_default_note(cx: &mut Registrar, find: NoteFinder) {
    let owner = cx.owner();
    cx.set_global(DefaultNote(owner, find));
}

fn default_finder(cx: &App) -> Option<NoteFinder> {
    let &DefaultNote(owner, find) = cx.try_global()?;
    is_on(cx, owner).then_some(find)
}

/// Se há quem diga a nota de uma tarefa pedida sem nota.
pub fn has_default_note(cx: &App) -> bool {
    default_finder(cx).is_some()
}

/// A nota de uma tarefa pedida sem nota; `None` se ninguém a diz ou se quem
/// diz não conseguiu (e já avisou).
pub fn default_note(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Option<VaultPath> {
    default_finder(cx)?(workspace, window, cx)
}

impl Workspace {
    /// O servidor MCP gravou estes arquivos: segue o caminho do vigia, então uma
    /// aba sem alterações recarrega e uma com alterações cai no fluxo de conflito.
    pub fn external_changed(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(fs) = self.fs(cx) else {
            return;
        };
        let changed = paths.iter().filter_map(|path| fs.relative(path)).collect();
        self.disk_changed(Scope::Paths(changed), window, cx);
    }

    /// Chegaram arquivos de outro computador, junto com o que há em `.scriba/`,
    /// que o vigia não olha: relê tudo, sem tocar na sessão aberta.
    pub fn vault_received(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| store.reload(cx));
        self.disk_changed(Scope::All, window, cx);
        cx.defer(runtime::received);
    }

    /// Cumpre um pedido de fora (link ou linha de comando) no vault pedido,
    /// trocando de vault antes se for outro.
    pub fn run_external(
        &mut self,
        external: External,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let External {
            vault,
            action,
            from_link,
        } = external;
        let open_here = self
            .fs(cx)
            .zip(VaultFs::open(&vault).ok())
            .is_some_and(|(fs, wanted)| fs.root() == wanted.root());
        if open_here {
            return self.perform(action, from_link, window, cx);
        }
        let then: super::tabs::Then =
            Box::new(move |this, window, cx| this.perform(action, from_link, window, cx));
        self.switch_vault_then(vault, VaultMode::Normal, Some(then), window, cx);
    }

    fn perform(
        &mut self,
        action: Action,
        from_link: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(fs) = self.fs(cx) else {
            return;
        };
        match action {
            Action::Open {
                target,
                create,
                line,
            } => self.open_requested(&fs, &target, create, line, window, cx),
            Action::New { name, content } => {
                self.new_requested(&fs, &name, content, from_link, window, cx)
            }
            Action::Task { text, note, due } => {
                let task = TaskToAdd {
                    text,
                    note,
                    due,
                    from_link,
                };
                let Some(&TaskRequest(owner, handler)) = cx.try_global() else {
                    return;
                };
                if is_on(cx, owner) {
                    handler(self, task, window, cx);
                } else {
                    let message = t("external.task_off");
                    window.push_notification(Notification::warning(message), cx);
                }
            }
        }
    }

    /// `open`: o nome é conferido como caminho do vault e resolvido como um wikilink.
    fn open_requested(
        &mut self,
        fs: &VaultFs,
        target: &str,
        create: bool,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if VaultPath::new(target).is_err() {
            return self.warn_not_found(target, window, cx);
        }
        match fs.vault().find_note(target, &file_kinds(cx).extensions()) {
            Ok(Some(note)) => match line {
                Some(line) => self.open_line(&note, line as usize, None, window, cx),
                None => self.open_note(&note, false, window, cx),
            },
            Ok(None) if create => self.create_and_open(fs, target, "", window, cx),
            Ok(None) => self.warn_not_found(target, window, cx),
            Err(_) => {
                let message = tf("error.vault", &[("path", &fs.root().display().to_string())]);
                self.toast_error(message, window, cx);
            }
        }
    }

    pub fn warn_not_found(&self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        let message = tf("external.not_found", &[("note", target)]);
        window.push_notification(Notification::warning(message), cx);
    }

    /// `new`: vindo de link, só o aceite do diálogo cria; da linha de comando, cria direto.
    fn new_requested(
        &mut self,
        fs: &VaultFs,
        name: &str,
        content: String,
        from_link: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let note = match fs.note_path(None, name) {
            Ok(note) => note,
            Err(error) => return self.report(error, window, cx),
        };
        if fs
            .vault()
            .absolute_path(&note)
            .is_ok_and(|full| full.exists())
        {
            let message = tf("external.exists", &[("note", note.as_str())]);
            return window.push_notification(Notification::warning(message), cx);
        }
        if from_link {
            self.confirm_new_note(fs.root(), note, content, window, cx);
        } else {
            self.create_and_open(fs, name, &content, window, cx);
        }
    }

    /// Cria a nota (nunca sobrescreve) e a abre.
    pub(super) fn create_and_open(
        &mut self,
        fs: &VaultFs,
        name: &str,
        content: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let created = fs
            .note_path(None, name)
            .and_then(|note| fs.create_note_at(&note, content));
        match created {
            Ok(note) => self.open_note(&note, false, window, cx),
            Err(error) => self.report(error, window, cx),
        }
    }
}
