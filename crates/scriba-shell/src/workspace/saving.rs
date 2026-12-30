//! Salvamento das abas e conferência com o disco.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::vault::{VaultPath, conflict_name};

use super::document::DiskChange;
use super::file_kinds::file_kinds;
use super::fs::FsError;
use super::tabs::{AUTOSAVE_DELAY, Content, OpenNote, Tab, Then};
use super::{Workspace, cause};
use crate::app;
use crate::i18n::{t, tf};
use crate::views::runtime;

impl OpenNote {
    /// Leva ao documento o que a vista própria ainda não tinha escrito.
    pub(super) fn flush(&mut self, cx: &mut App) {
        let Some(custom) = &self.custom else { return };
        let before = self.view.read(cx).text(cx);
        custom.flush(cx);
        let after = self.view.read(cx).text(cx);
        // Só o que saiu agora: o que o usuário descartou não volta.
        if after != before {
            self.document.set_text(after);
        }
    }
}

impl Workspace {
    pub(super) fn flush_tab(&mut self, id: u64, cx: &mut App) {
        if let Some(note) = self.note_mut(id) {
            note.flush(cx);
        }
    }

    pub(super) fn flush_tabs(&mut self, cx: &mut App) {
        for id in self.tab_ids() {
            self.flush_tab(id, cx);
        }
    }

    /// [`Self::flush_tab`] para quando nenhuma gravação vem logo a seguir.
    pub(super) fn flush_and_schedule(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.flush_tab(id, cx);
        if app::settings(cx).autosave {
            self.schedule_save(id, window, cx);
        }
    }

    /// (Re)começa a contagem do salvamento automático.
    pub(crate) fn schedule_save(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.note_mut(id) else {
            return;
        };
        if !note.document.is_dirty() || note.blocked {
            return;
        }
        note.save = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            this.update_in(cx, |this, window, cx| {
                this.save_tab(id, window, cx);
            })
            .ok();
        }));
    }

    /// Grava a aba. `false` quer dizer que há texto local fora do disco.
    pub(crate) fn save_tab(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(fs) = self.fs(cx) else { return true };
        self.flush_tab(id, cx);
        let Some(note) = self.note_mut(id) else {
            return true;
        };
        if !note.document.is_dirty() {
            return true;
        }
        if note.blocked {
            return self.preserve_local(id, window, cx);
        }
        let result = fs.write(&note.path, note.document.text(), note.document.stamp());
        match result {
            Ok(stamp) => {
                note.document.saved(stamp);
                note.failed = false;
                let (path, text) = (note.path.clone(), note.document.text().to_owned());
                self.index
                    .update(cx, |index, cx| index.note_saved(&path, &text, cx));
                cx.notify();
                true
            }
            // Mudou ou sumiu no disco desde a leitura.
            Err(FsError::Conflict | FsError::NotFound) => {
                self.check_disk(id, window, cx);
                self.note_mut(id)
                    .is_none_or(|note| !note.document.is_dirty())
            }
            Err(error) => {
                note.failed = true;
                let name = note.path.name().to_owned();
                let message = tf("error.save", &[("name", &name), ("error", &cause(error))]);
                self.toast_error(message, window, cx);
                cx.notify();
                false
            }
        }
    }

    /// Grava todas as abas que têm texto fora do disco.
    pub fn save_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for id in self.tab_ids() {
            self.save_tab(id, window, cx);
        }
    }

    pub fn save_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.panes.active().map(|tab| tab.id) {
            self.save_tab(id, window, cx);
        }
    }

    /// Grava `content` num arquivo novo ao lado da nota da aba.
    fn write_copy(&mut self, id: u64, content: &str, cx: &mut Context<Self>) -> Option<VaultPath> {
        let fs = self.fs(cx)?;
        let kinds = file_kinds(cx);
        let note = self.note_mut(id)?;
        let time = jiff::Zoned::now().strftime("%Y-%m-%d %H%M%S").to_string();
        // A de um tipo de plugin continua desse tipo; a de outro arquivo é uma
        // nota.
        let suffix = kinds.of(&note.path).map_or("md", |kind| kind.suffix);
        let stem = kinds.display_name(&note.path);
        let name = conflict_name(stem, &t("conflict.label"), &time, Some(suffix));
        let copy = fs.write_conflict_copy(&note.path, &name, content).ok()?;
        self.index
            .update(cx, |index, cx| index.note_saved(&copy, content, cx));
        Some(copy)
    }

    fn notify_conflict(
        &self,
        key: &str,
        name: &str,
        copy: &VaultPath,
        window: &mut Window,
        cx: &mut App,
    ) {
        let message = tf(key, &[("name", name), ("copy", copy.name())]);
        window.push_notification(
            Notification::warning(message)
                .title(t("conflict.title"))
                .autohide(false),
            cx,
        );
    }

    /// Para uma aba bloqueada: tenta de novo salvar o texto local numa cópia e,
    /// conseguindo, volta a mostrar o disco.
    fn preserve_local(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(local) = self
            .note_mut(id)
            .map(|note| note.document.text().to_owned())
        else {
            return true;
        };
        let Some(copy) = self.write_copy(id, &local, cx) else {
            self.toast_error(t("error.copy"), window, cx);
            return false;
        };
        let Some(note) = self.note_mut(id) else {
            return true;
        };
        note.document.discard();
        note.blocked = false;
        note.failed = false;
        let (view, text, name) = (
            note.view.clone(),
            note.document.text().to_owned(),
            note.path.name().to_owned(),
        );
        view.update(cx, |view, cx| view.set_text(&text, cx));
        self.refresh_tree(cx);
        self.notify_conflict("conflict.body", &name, &copy, window, cx);
        cx.notify();
        true
    }

    // ----- Disco -----

    /// Confere a nota da aba contra o arquivo.
    pub(crate) fn check_disk(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fs) = self.fs(cx) else { return };
        // O que a vista ainda não escreveu também é texto local.
        self.flush_tab(id, cx);
        let Some(note) = self.note_mut(id) else {
            return;
        };
        if note.blocked {
            return;
        }
        let read = fs.read(&note.path);
        let name = note.path.name().to_owned();
        match read {
            Ok(disk) => match note.document.disk_changed(disk) {
                DiskChange::Unchanged => {
                    // Só a marca mudou: o que estava pendente pode ser gravado.
                    if app::settings(cx).autosave {
                        self.schedule_save(id, window, cx);
                    }
                }
                DiskChange::Reload => {
                    let dirty = note.document.is_dirty();
                    self.show_document(id, cx);
                    // Só os fins de linha mudaram: o que faltava gravar segue.
                    if dirty && app::settings(cx).autosave {
                        self.schedule_save(id, window, cx);
                    }
                }
                DiskChange::Conflict { local } => {
                    note.save = None;
                    let view = note.view.clone();
                    match self.write_copy(id, &local, cx) {
                        Some(copy) => {
                            self.show_document(id, cx);
                            self.refresh_tree(cx);
                            self.notify_conflict("conflict.body", &name, &copy, window, cx);
                        }
                        None => {
                            // A vista ainda tem o texto local: ele continua valendo.
                            let local = view.read(cx).text(cx);
                            if let Some(note) = self.note_mut(id) {
                                note.document.set_text(local);
                                note.blocked = true;
                            }
                            let message = t("error.copy");
                            self.toast_error(message, window, cx);
                        }
                    }
                }
            },
            // Sumiu ou virou outra coisa.
            Err(FsError::NotFound | FsError::NotUtf8) => {
                if note.document.is_dirty() {
                    let local = note.document.text().to_owned();
                    match self.write_copy(id, &local, cx) {
                        Some(copy) => {
                            self.remove_tab(id, window, cx);
                            self.refresh_tree(cx);
                            self.notify_conflict("conflict.removed", &name, &copy, window, cx);
                        }
                        None => {
                            // Sem onde guardar, a aba fica aberta com o texto.
                            if let Some(note) = self.note_mut(id) {
                                note.failed = true;
                                note.save = None;
                            }
                        }
                    }
                } else {
                    self.remove_tab(id, window, cx);
                }
            }
            // Falha passageira (arquivo em uso): o próximo aviso confere de novo.
            Err(_) => {}
        }
        cx.notify();
    }

    /// Executa `then` quando nenhuma das abas tiver texto fora do disco. Com
    /// salvamento automático grava sozinho; o que sobrar, pergunta.
    pub(crate) fn with_saved(
        &mut self,
        ids: Vec<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Then,
    ) {
        for id in &ids {
            self.flush_tab(*id, cx);
        }
        if app::settings(cx).autosave {
            for id in &ids {
                self.save_tab(*id, window, cx);
            }
        }
        let dirty: Vec<u64> = ids
            .into_iter()
            .filter(|id| {
                self.tab(*id)
                    .and_then(Tab::note)
                    .is_some_and(|note| note.document.is_dirty())
            })
            .collect();
        if dirty.is_empty() {
            then(self, window, cx);
        } else {
            self.ask_unsaved(dirty, then, window, cx);
        }
    }

    pub(crate) fn discard_changes(&mut self, ids: &[u64]) {
        for id in ids {
            if let Some(note) = self.note_mut(*id) {
                note.save = None;
                note.blocked = false;
                note.document.discard();
            }
        }
    }

    /// Resposta ao botão de fechar da janela: `true` deixa fechar já. Com um
    /// serviço por terminar ou uma pergunta a fazer, a janela fecha depois.
    pub(crate) fn request_window_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(question) = runtime::question_before_exit(cx) else {
            return self.close_when_done(window, cx);
        };
        let close = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if this.close_when_done(window, cx) {
                window.remove_window();
            }
        };
        self.ask_to_exit(question, window, cx, Box::new(close));
        false
    }

    /// Como [`Self::request_window_close`], já respondida a pergunta.
    fn close_when_done(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let pending = runtime::exiting(cx);
        if pending.is_empty() {
            return self.close_if_saved(window, cx);
        }
        let close = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if this.close_if_saved(window, cx) {
                window.remove_window();
            }
        };
        self.after(pending, window, cx, Box::new(close));
        false
    }

    /// `true` se dá para fechar já; senão pergunta, e fecha depois da resposta.
    fn close_if_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let ids = self.tab_ids();
        self.flush_tabs(cx);
        if app::settings(cx).autosave {
            self.save_all(window, cx);
        }
        let dirty = self
            .panes
            .iter()
            .filter_map(Tab::note)
            .any(|note| note.document.is_dirty());
        if dirty && !window.has_active_dialog(cx) {
            self.with_saved(
                ids,
                window,
                cx,
                Box::new(|_, window, _| window.remove_window()),
            );
        }
        !dirty
    }

    /// Última chance ao sair sem passar pela janela.
    pub(crate) fn flush_on_quit(&mut self, cx: &mut Context<Self>) {
        self.flush_tabs(cx);
        if !app::settings(cx).autosave {
            return;
        }
        let Some(fs) = self.fs(cx) else { return };
        for tab in self.panes.iter_mut() {
            if let Content::Note(note) = &mut tab.content
                && note.document.is_dirty()
                && !note.blocked
                && let Ok(stamp) = fs.write(&note.path, note.document.text(), note.document.stamp())
            {
                note.document.saved(stamp);
            }
        }
    }
}
