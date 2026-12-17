//! Abas: abrir, gravar, fechar e acompanhar o disco.
//!
//! Regra de ouro: texto do usuário nunca é descartado sem ele pedir. Se não dá
//! para gravar, a aba continua aberta; se o disco mudou, o texto local vai para
//! um arquivo ao lado antes de a aba mostrar o disco.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::api::bind_property_types;
use super::document::Document;
use super::fs::FsError;
use super::linking::install_resolvers;
use super::note_view::{NoteMode, NoteView};
use super::panels::ViewRegistry;
use super::{Workspace, cause};
use super::{base_blocks, query_blocks};
use crate::app;
use crate::editor::Format;
use crate::editor::MarkdownEditor;
use crate::i18n::{t, tf};
use crate::views::base::BaseView;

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
    /// A tabela de um `.base`; o `view` é o texto dela.
    pub base: Option<Entity<BaseView>>,
    /// A cópia de conflito não pôde ser gravada: o disco não pode ser sobrescrito.
    pub blocked: bool,
    /// A última gravação falhou.
    pub failed: bool,
    pub(super) save: Option<Task<()>>,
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

    /// O ícone da aba: o da vista, ou o de nota (ou de base).
    pub fn icon(&self, cx: &App) -> IconName {
        match &self.content {
            Content::Note(note) if note.path.is_base() => IconName::Table,
            Content::Note(_) => IconName::FileText,
            Content::View(id) => cx
                .global::<ViewRegistry>()
                .get(id)
                .map_or(IconName::FileText, |spec| spec.icon),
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

    /// O id da aba em foco.
    pub fn active_tab_id(&self) -> Option<u64> {
        self.panes.active().map(|tab| tab.id)
    }

    pub fn active_path(&self) -> Option<VaultPath> {
        self.active_note().map(|note| note.path.clone())
    }

    /// O texto da nota em foco, como está no editor.
    pub fn active_text(&self) -> Option<&str> {
        self.active_note().map(|note| note.document.text())
    }

    /// A tabela da base em foco, se a aba for de um `.base`.
    pub fn active_base(&self) -> Option<Entity<BaseView>> {
        self.active_note()?.base.clone()
    }

    /// Alterna a base em foco entre a tabela e o texto.
    pub fn toggle_base_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(base) = self.active_base() else {
            return;
        };
        base.update(cx, |base, cx| base.toggle_source(cx));
        self.focus_active(window, cx);
    }

    /// Leva o foco do teclado ao primeiro resultado de um bloco de consulta da
    /// nota em foco.
    pub fn focus_query_results(&mut self, cx: &mut Context<Self>) {
        self.query_blocks
            .update(cx, |blocks, cx| blocks.focus_results(cx));
        if let Some(editor) = self.active_editor(cx) {
            editor.update(cx, |editor, cx| editor.refresh_code_views(cx));
        }
    }

    /// O editor da nota em foco.
    pub fn active_editor(&self, cx: &App) -> Option<Entity<MarkdownEditor>> {
        let view = self.editable_note(cx)?.view.clone();
        Some(view.read(cx).editor().clone())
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
            let mode = default_note_mode(cx);
            if let Err(error) = self.push_note(path, mode, window, cx) {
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
        mode: NoteMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), FsError> {
        let fs = self.fs(cx).ok_or(FsError::NotFound)?;
        // Um `.base` não é Markdown: só faz sentido como texto.
        let mode = if path.is_base() {
            NoteMode::Source
        } else {
            mode
        };
        let document = Document::new(fs.read(path)?);
        let appearance = app::settings(cx).editor.clone();
        let view =
            cx.new(|cx| NoteView::new(document.text(), mode, appearance, path.stem(), window, cx));
        let folded = self
            .store
            .read(cx)
            .session()
            .folds
            .get(path.as_str())
            .to_vec();
        view.update(cx, |view, cx| view.restore_folds(&folded, cx));
        let base = path.is_base().then(|| {
            let (note, index) = (view.clone(), self.index.clone());
            let (workspace, store) = (cx.entity().downgrade(), self.store.clone());
            cx.new(|cx| BaseView::new(note, index, workspace, store, window, cx))
        });
        let id = self.next_tab;
        self.next_tab += 1;
        let subscription = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            this.note_event(id, event, window, cx)
        });
        let location = Rc::new(RefCell::new(path.clone()));
        let data = self.index.read(cx).shared();
        let ready = self.index.read(cx).is_ready();
        let vault = fs.vault().clone();
        let editor = view.read(cx).editor().clone();
        bind_property_types(&editor, &self.store, cx);
        install_resolvers(
            &editor,
            data,
            vault,
            location.clone(),
            (self.store.clone(), self.block_requests.clone()),
            ready,
            cx,
        );
        query_blocks::install(&self.query_blocks, &editor, cx);
        base_blocks::install(&self.base_blocks, id, &editor, cx);
        self.panes.push(Tab {
            id,
            content: Content::Note(OpenNote {
                location,
                path: path.clone(),
                document,
                view,
                base,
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
        // Navegar dentro da aba mantém o modo dela.
        let mode = self
            .active_note()
            .map_or_else(|| default_note_mode(cx), |note| note.view.read(cx).mode());
        if let Err(error) = self.push_note(path, mode, window, cx) {
            self.report_open(path, error, window, cx);
            return;
        }
        let Some(new_tab) = self
            .panes
            .close(pane, self.panes.panes()[pane].items.len() - 1)
        else {
            return;
        };
        self.panes.replace(pane, index, new_tab);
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
        if let Some(view) = self.editable_note(cx).map(|note| note.view.clone()) {
            view.update(cx, |view, cx| view.focus(window, cx));
        } else if let Some(base) = self.active_base() {
            base.update(cx, |base, cx| base.focus_table(window, cx));
        } else if let Some(Content::View(id)) = self.panes.active().map(|tab| &tab.content)
            && let Some(focus) = self.view_focus.get(id)
        {
            focus.focus(window, cx);
        }
    }

    /// Abre a busca (ou a substituição) dentro da nota em foco.
    pub fn open_find(&mut self, replacing: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.active_editor(cx) else {
            return;
        };
        editor.update(cx, |editor, cx| editor.open_find(replacing, window, cx));
    }

    /// Roda `run` no editor da nota em foco.
    pub fn edit_active(
        &mut self,
        run: impl FnOnce(&mut MarkdownEditor, &mut Context<MarkdownEditor>),
        cx: &mut Context<Self>,
    ) {
        if let Some(editor) = self.active_editor(cx) {
            editor.update(cx, run);
        }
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
        // O editor de origem deixa de existir na tela sem avisar que o mouse saiu.
        self.end_preview(cx);
        let open = self.tab_ids();
        self.base_blocks
            .update(cx, |blocks, _| blocks.keep_tabs(&open));
        let active = self.active_path();
        if let Some(view) = self.active_note().map(|note| note.view.clone()) {
            view.update(cx, |view, cx| view.refresh_today(cx));
        }
        let changed = self.vault.update(cx, |vault, cx| {
            let changed = vault.active != active;
            if changed {
                vault.active = active.clone();
                cx.notify();
            }
            changed
        });
        if let Some(path) = active.filter(|_| changed) {
            self.remember_opened(&path, cx);
        }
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
        // Um .base não é Markdown: fica sempre em Fonte.
        if mode != NoteMode::Source && self.active_path().is_some_and(|path| path.is_base()) {
            return;
        }
        if let Some(view) = self.active_note().map(|note| note.view.clone()) {
            view.update(cx, |view, cx| view.set_mode(mode, cx));
            self.focus_active(window, cx);
        }
        cx.notify();
    }

    /// O modo da nota em foco.
    pub fn mode(&self, cx: &App) -> NoteMode {
        self.active_note()
            .map_or_else(|| default_note_mode(cx), |note| note.view.read(cx).mode())
    }

    pub fn cycle_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = self.mode(cx).next();
        self.set_mode(mode, window, cx);
    }

    // ----- Gravar -----

    /// Leva à vista o texto do documento.
    pub(super) fn show_document(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(note) = self.note_mut(id) else {
            return;
        };
        let (view, text) = (note.view.clone(), note.document.text().to_owned());
        view.update(cx, |view, cx| view.set_text(&text, cx));
    }

    // ----- Fechar -----

    pub(super) fn remove_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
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
        if let Some(id) = self.panes.active().map(|tab| tab.id)
            && !self.is_pinned_tab(id)
        {
            self.close_tab(id, window, cx);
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

/// Decisão 8: a aba nova abre no modo padrão, não no último escolhido.
pub(crate) fn default_note_mode(cx: &App) -> NoteMode {
    NoteMode::from(app::settings(cx).editor.default_mode)
}

#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tests;
