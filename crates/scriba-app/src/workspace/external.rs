//! Pedidos de fora: o que a linha de comando e outra instância pedem para abrir.

use std::path::PathBuf;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_features::tasks::append_task;

use super::Workspace;
use super::external_dialog::Confirm;
use super::file_kinds::file_kinds;
use super::fs::{FsError, VaultFs};
use super::index::Scope;
use super::panels::VaultMode;
use crate::i18n::{t, tf};
use crate::single_instance::{Action, External};
use crate::views::daily;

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
                self.task_requested(&fs, text, note, due, from_link, window, cx)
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

    fn warn_not_found(&self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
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

    /// `task add`: a linha vai para a nota pedida, ou para a diária. Vindo de
    /// link, só o aceite grava (e só ele cria a nota diária).
    #[allow(clippy::too_many_arguments)]
    fn task_requested(
        &mut self,
        fs: &VaultFs,
        text: String,
        note: Option<String>,
        due: Option<String>,
        from_link: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let due_date = due.as_deref().and_then(|due| due.parse().ok());
        // Só confere o texto e o prazo; a linha de verdade sai de `edit_note`.
        let Ok(line) = append_task("", &text, due_date) else {
            let message = t("external.task_invalid");
            return window.push_notification(Notification::warning(message), cx);
        };
        let target = match note.as_deref() {
            None => None,
            Some(name) => match fs.vault().find_note(name, &file_kinds(cx).extensions()) {
                Ok(Some(found)) if found.is_note() => Some(found),
                _ => return self.warn_not_found(name, window, cx),
            },
        };
        if !from_link {
            return self.add_task(target, &text, due_date, window, cx);
        }
        let confirm = Confirm {
            title: "external.task_title",
            warning: "external.task_warning",
            rows: vec![
                ("external.new_vault", fs.root().display().to_string()),
                (
                    "external.new_path",
                    target.as_ref().map_or_else(
                        || t("external.task_daily").to_string(),
                        |note| note.as_str().to_owned(),
                    ),
                ),
                (
                    "external.task_due",
                    due.clone()
                        .unwrap_or_else(|| t("external.task_no_due").to_string()),
                ),
            ],
            body: line.trim_end().to_owned(),
            ok: "external.task_confirm",
        };
        let accept = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.add_task(target.clone(), &text, due_date, window, cx)
        };
        self.confirm_external(confirm, accept, window, cx);
    }

    /// Acrescenta a tarefa ao fim da nota (a diária, sem nota) por `edit_note`.
    fn add_task(
        &mut self,
        note: Option<VaultPath>,
        text: &str,
        due: Option<jiff::civil::Date>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = match note {
            Some(path) => path,
            None => match daily::ensure_today(self, window, cx) {
                Some((path, _)) => path,
                None => return,
            },
        };
        let change =
            |current: &str| append_task(current, text, due).unwrap_or_else(|_| current.to_owned());
        match self.edit_note(&path, change, window, cx) {
            Ok(()) => {}
            Err(FsError::Conflict) => {
                let message = tf("external.task_blocked", &[("note", path.as_str())]);
                window.push_notification(Notification::warning(message), cx);
            }
            Err(error) => self.report(error, window, cx),
        }
    }
}
