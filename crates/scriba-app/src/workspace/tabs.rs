//! Abas: abrir, gravar, fechar e acompanhar o disco.
//!
//! Regra de ouro: texto do usuário nunca é descartado sem ele pedir. Se não dá
//! para gravar, a aba continua aberta; se o disco mudou, o texto local vai para
//! um arquivo ao lado antes de a aba mostrar o disco.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::document::{DiskChange, Document, conflict_name};
use super::fs::FsError;
use super::linking::install_resolvers;
use super::note_view::{NoteMode, NoteView, NoteViewEvent};
use super::panels::ViewRegistry;
use super::{Workspace, cause};
use crate::app;
use crate::editor::Format;
use crate::editor::MarkdownEditor;
use crate::i18n::{t, tf};

/// Espera sem digitação antes de gravar sozinho.
pub(crate) const AUTOSAVE_DELAY: Duration = Duration::from_secs(1);

pub(crate) struct Tab {
    pub id: u64,
    pub content: Content,
}

pub(crate) enum Content {
    Note(OpenNote),
    /// Uma vista registrada na área principal (configurações etc.).
    View(&'static str),
}

pub(crate) struct OpenNote {
    pub path: VaultPath,
    /// O mesmo caminho, para os resolvedores de links da vista.
    pub location: Rc<RefCell<VaultPath>>,
    pub document: Document,
    pub view: Entity<NoteView>,
    /// A cópia de conflito não pôde ser gravada: o disco não pode ser sobrescrito.
    pub blocked: bool,
    /// A última gravação falhou.
    pub failed: bool,
    save: Option<Task<()>>,
    _subscription: Subscription,
}

impl Tab {
    pub fn note(&self) -> Option<&OpenNote> {
        match &self.content {
            Content::Note(note) => Some(note),
            Content::View(_) => None,
        }
    }

    pub fn note_path_text(&self) -> Option<String> {
        self.note().map(|note| note.path.as_str().to_owned())
    }

    pub fn title(&self, cx: &App) -> SharedString {
        match &self.content {
            Content::Note(note) => note.path.stem().to_owned().into(),
            Content::View(id) => cx
                .global::<ViewRegistry>()
                .get(id)
                .map_or_else(SharedString::default, |spec| t(spec.title_key)),
        }
    }

    /// Se a aba mostra o ponto de "não gravada".
    pub fn shows_unsaved(&self, autosave: bool) -> bool {
        self.note().is_some_and(|note| {
            note.document.is_dirty() && (!autosave || note.failed || note.blocked)
        })
    }
}

/// O que fazer depois que as abas estiverem gravadas ou descartadas.
pub(crate) type Then = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// `path` é `base` ou está dentro dela, sem diferenciar maiúsculas.
pub(crate) fn is_under(path: &VaultPath, base: &VaultPath) -> bool {
    let path = path.as_str().to_lowercase();
    let base = base.as_str().to_lowercase();
    path.strip_prefix(&base)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

impl Workspace {
    pub(crate) fn tab_ids(&self) -> Vec<u64> {
        self.panes.iter().map(|tab| tab.id).collect()
    }

    pub(crate) fn tab(&self, id: u64) -> Option<&Tab> {
        self.panes.iter().find(|tab| tab.id == id)
    }

    pub(crate) fn note_mut(&mut self, id: u64) -> Option<&mut OpenNote> {
        match &mut self.panes.iter_mut().find(|tab| tab.id == id)?.content {
            Content::Note(note) => Some(note),
            Content::View(_) => None,
        }
    }

    pub(crate) fn active_note(&self) -> Option<&OpenNote> {
        self.panes.active().and_then(Tab::note)
    }

    /// Os caminhos das notas abertas, painel por painel.
    pub fn open_notes(&self) -> Vec<VaultPath> {
        self.panes
            .iter()
            .filter_map(Tab::note)
            .map(|note| note.path.clone())
            .collect()
    }

    pub fn active_path(&self) -> Option<VaultPath> {
        self.active_note().map(|note| note.path.clone())
    }

    /// O texto da nota em foco, como está no editor.
    pub fn active_text(&self) -> Option<&str> {
        self.active_note().map(|note| note.document.text())
    }

    /// O editor da nota em foco.
    pub fn active_editor(&self, cx: &App) -> Option<Entity<MarkdownEditor>> {
        self.active_note()
            .map(|note| note.view.read(cx).editor().clone())
    }

    // ----- Abrir -----

    /// Abre a nota numa aba, ou ativa a aba que já a mostra. Com `split`, num
    /// painel à direita.
    pub fn open_note(
        &mut self,
        path: &VaultPath,
        split: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wanted = path.as_str().to_lowercase();
        let existing = self.panes.position(|tab| {
            tab.note()
                .is_some_and(|note| note.path.as_str().to_lowercase() == wanted)
        });
        if let Some((pane, index)) = existing {
            self.panes.activate(pane, index);
        } else {
            if let Err(error) = self.push_note(path, window, cx) {
                self.report_open(path, error, window, cx);
                return;
            }
            if split {
                self.panes.split_right();
            }
        }
        self.after_tab_change(window, cx);
        self.focus_active(window, cx);
    }

    pub(crate) fn report_open(
        &self,
        path: &VaultPath,
        error: FsError,
        window: &mut Window,
        cx: &mut App,
    ) {
        let name = path.name();
        let message = match error {
            FsError::NotUtf8 => tf("error.not_utf8", &[("name", name)]),
            error => tf(
                "error.open_note",
                &[("name", name), ("error", &cause(error))],
            ),
        };
        self.toast_error(message, window, cx);
    }

    /// Lê a nota e a acrescenta ao painel em foco.
    pub(crate) fn push_note(
        &mut self,
        path: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), FsError> {
        let fs = self.fs(cx).ok_or(FsError::NotFound)?;
        let document = Document::new(fs.read(path)?);
        let mode = self.mode;
        let appearance = app::settings(cx).editor.clone();
        let view = cx.new(|cx| NoteView::new(document.text(), mode, appearance, cx));
        let id = self.next_tab;
        self.next_tab += 1;
        let subscription = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            this.note_event(id, event, window, cx)
        });
        let location = Rc::new(RefCell::new(path.clone()));
        let data = self.index.read(cx).shared();
        install_resolvers(&view, data, fs.vault().clone(), location.clone(), cx);
        self.panes.push(Tab {
            id,
            content: Content::Note(OpenNote {
                location,
                path: path.clone(),
                document,
                view,
                blocked: false,
                failed: false,
                save: None,
                _subscription: subscription,
            }),
        });
        Ok(())
    }

    /// Mostra `path` no lugar da aba `id`, que já está gravada.
    pub(crate) fn replace_tab(
        &mut self,
        id: u64,
        path: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((pane, index)) = self.panes.position(|tab| tab.id == id) else {
            return;
        };
        self.panes.activate(pane, index);
        if let Err(error) = self.push_note(path, window, cx) {
            self.report_open(path, error, window, cx);
            return;
        }
        let last = self.panes.panes()[pane].items.len() - 1;
        self.panes.move_tab((pane, last), pane, index);
        self.panes.close(pane, index + 1);
        self.panes.activate(pane, index);
        self.after_tab_change(window, cx);
        self.focus_active(window, cx);
    }

    /// Troca o texto da aba por uma mudança feita pelo próprio aplicativo.
    pub(crate) fn replace_text(&mut self, id: u64, text: String, cx: &mut Context<Self>) {
        let Some(note) = self.note_mut(id) else {
            return;
        };
        let view = note.view.clone();
        view.update(cx, |view, cx| view.set_text(&text, cx));
        note.document.set_text(text);
    }

    /// Como [`Self::replace_text`], mas pelo histórico do editor: dá para
    /// desfazer.
    pub(crate) fn edit_text(
        &mut self,
        id: u64,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(note) = self.note_mut(id) else {
            return;
        };
        let view = note.view.clone();
        view.update(cx, |view, cx| view.edit_text(&text, window, cx));
        note.document.set_text(text);
    }

    /// Insere `chunk` em `at` sem que o desfazer o tire; `text` é a nota já
    /// com ele.
    pub(crate) fn insert_permanent(
        &mut self,
        id: u64,
        at: usize,
        chunk: &str,
        text: String,
        cx: &mut Context<Self>,
    ) {
        let Some(note) = self.note_mut(id) else {
            return;
        };
        let view = note.view.clone();
        view.update(cx, |view, cx| view.insert_permanent(at, chunk, cx));
        note.document.set_text(text);
    }

    pub(crate) fn open_view_tab(
        &mut self,
        view: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let existing = self
            .panes
            .position(|tab| matches!(tab.content, Content::View(id) if id == view));
        if let Some((pane, index)) = existing {
            self.panes.activate(pane, index);
        } else {
            let id = self.next_tab;
            self.next_tab += 1;
            self.panes.push(Tab {
                id,
                content: Content::View(view),
            });
        }
        self.after_tab_change(window, cx);
        self.focus_active(window, cx);
    }

    // ----- Estado que segue as abas -----

    /// Leva o foco do teclado para a nota ou a vista visível, ou para a janela.
    pub(crate) fn focus_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if let Some(view) = self.active_note().map(|note| note.view.clone()) {
            view.update(cx, |view, cx| view.focus(window, cx));
        } else if let Some(Content::View(id)) = self.panes.active().map(|tab| &tab.content)
            && let Some(focus) = self.view_focus.get(id)
        {
            focus.focus(window, cx);
        }
    }

    /// Abre a busca (ou a substituição) dentro da nota em foco.
    pub fn open_find(&mut self, replacing: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.active_note().map(|note| note.view.clone()) else {
            return;
        };
        let editor = view.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.open_find(replacing, window, cx));
    }

    /// Formata a seleção da nota em foco.
    pub fn format(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.active_note().map(|note| note.view.clone()) else {
            return;
        };
        view.update(cx, |view, cx| view.format(format, cx));
        self.focus_active(window, cx);
    }

    /// Chamado sempre que as abas ou a aba ativa mudam.
    pub(crate) fn after_tab_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.active_path();
        if let Some(view) = self.active_note().map(|note| note.view.clone()) {
            view.update(cx, |view, cx| view.refresh_today(cx));
        }
        self.vault.update(cx, |vault, cx| {
            if vault.active != active {
                vault.active = active;
                cx.notify();
            }
        });
        let title = [
            self.panes.active().map(|tab| tab.title(cx).to_string()),
            self.vault.read(cx).name(),
            Some("Scriba".to_owned()),
        ];
        let title: Vec<String> = title.into_iter().flatten().collect();
        window.set_window_title(&title.join(" - "));
        self.remember_session(cx);
        cx.notify();
    }

    pub(crate) fn activate_tab(
        &mut self,
        pane: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panes.activate(pane, index);
        self.after_tab_change(window, cx);
        self.focus_active(window, cx);
    }

    pub(crate) fn focus_pane(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.active_pane() != pane {
            self.panes.focus_pane(pane);
            self.after_tab_change(window, cx);
        }
    }

    pub(crate) fn move_tab(
        &mut self,
        from: (usize, usize),
        to_pane: usize,
        to_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panes.move_tab(from, to_pane, to_index);
        self.after_tab_change(window, cx);
        self.focus_active(window, cx);
    }

    pub fn cycle_tabs(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.panes.cycle(forward);
        self.after_tab_change(window, cx);
        self.focus_active(window, cx);
    }

    pub fn split_right(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.split_right() {
            self.after_tab_change(window, cx);
            self.focus_active(window, cx);
        }
    }

    pub fn set_mode(&mut self, mode: NoteMode, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = mode;
        if let Some(view) = self.active_note().map(|note| note.view.clone()) {
            view.update(cx, |view, cx| view.set_mode(mode, cx));
            self.focus_active(window, cx);
        }
        cx.notify();
    }

    /// O modo da nota em foco.
    pub fn mode(&self, cx: &App) -> NoteMode {
        self.active_note()
            .map_or(self.mode, |note| note.view.read(cx).mode())
    }

    pub fn cycle_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = self.mode(cx).next();
        self.set_mode(mode, window, cx);
    }

    // ----- Gravar -----

    fn note_event(
        &mut self,
        id: u64,
        event: &NoteViewEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let NoteViewEvent::Link { target, wiki } = event {
            // Ctrl+clique abre numa aba nova.
            let new_tab = window.modifiers().secondary(cx);
            self.follow_link(id, target, *wiki, new_tab, window, cx);
        }
        if *event == NoteViewEvent::Changed {
            let Some(view) = self.note_mut(id).map(|note| note.view.clone()) else {
                return;
            };
            let text = view.read(cx).text(cx);
            if let Some(note) = self.note_mut(id) {
                note.document.set_text(text);
            }
            if app::settings(cx).autosave {
                self.schedule_save(id, window, cx);
            }
        }
        cx.notify();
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

    pub fn save_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.panes.active().map(|tab| tab.id) {
            self.save_tab(id, window, cx);
        }
    }

    /// Grava `content` num arquivo novo ao lado da nota da aba.
    fn write_copy(&mut self, id: u64, content: &str, cx: &mut Context<Self>) -> Option<VaultPath> {
        let fs = self.fs(cx)?;
        let note = self.note_mut(id)?;
        let time = jiff::Zoned::now().strftime("%Y-%m-%d %H%M%S").to_string();
        let name = conflict_name(note.path.stem(), &t("conflict.label"), &time);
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

    /// Leva à vista o texto do documento.
    fn show_document(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(note) = self.note_mut(id) else {
            return;
        };
        let (view, text) = (note.view.clone(), note.document.text().to_owned());
        view.update(cx, |view, cx| view.set_text(&text, cx));
    }

    // ----- Fechar -----

    fn remove_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some((pane, index)) = self.panes.position(|tab| tab.id == id) else {
            return;
        };
        let had_focus = self.focus.contains_focused(window, cx);
        self.panes.close(pane, index);
        self.after_tab_change(window, cx);
        if had_focus {
            self.focus_active(window, cx);
        }
    }

    pub(crate) fn close_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.with_saved(
            vec![id],
            window,
            cx,
            Box::new(move |this, window, cx| this.remove_tab(id, window, cx)),
        );
    }

    pub fn close_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.panes.active().map(|tab| tab.id) {
            self.close_tab(id, window, cx);
        }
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

    /// Resposta ao botão de fechar da janela: `true` deixa fechar já.
    pub(crate) fn request_window_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ids = self.tab_ids();
        if app::settings(cx).autosave {
            for id in &ids {
                self.save_tab(*id, window, cx);
            }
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

    // ----- Depois de operações no vault -----

    /// Atualiza as abas de notas movidas de `old` para `new`.
    pub(crate) fn retarget_tabs(&mut self, old: &VaultPath, new: &VaultPath) {
        for tab in self.panes.iter_mut() {
            if let Content::Note(note) = &mut tab.content
                && is_under(&note.path, old)
                && let Some(rest) = note.path.as_str().get(old.as_str().len()..)
                && let Ok(path) = VaultPath::new(&format!("{}{rest}", new.as_str()))
            {
                *note.location.borrow_mut() = path.clone();
                note.path = path;
            }
        }
    }

    pub(crate) fn tabs_under(&self, path: &VaultPath) -> Vec<u64> {
        self.panes
            .iter()
            .filter(|tab| tab.note().is_some_and(|note| is_under(&note.path, path)))
            .map(|tab| tab.id)
            .collect()
    }

    pub(crate) fn drop_tabs(&mut self, ids: &[u64], window: &mut Window, cx: &mut Context<Self>) {
        for id in ids {
            self.remove_tab(*id, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use scriba_core::vault::VaultPath;

    use super::is_under;

    fn path(value: &str) -> VaultPath {
        VaultPath::new(value).unwrap()
    }

    #[test]
    fn a_path_is_under_itself_and_its_folders() {
        assert!(is_under(&path("a/b.md"), &path("a")));
        assert!(is_under(&path("A/b.md"), &path("a")));
        assert!(is_under(&path("a/b.md"), &path("a/b.md")));
        assert!(!is_under(&path("ab/c.md"), &path("a")));
    }
}
