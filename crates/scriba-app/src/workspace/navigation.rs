//! Voltar e avançar entre as notas visitadas (a pilha de cada painel está em
//! `history.rs`). Só navegar de verdade entra no histórico: trocar de aba, abrir
//! vistas, a nota diária e a restauração da sessão não entram.

use scriba_core::vault::VaultPath;

use super::Workspace;
use super::history::{History, Visit};
use super::tabs::Content;
use gpui_kit::*;

impl Workspace {
    /// Abre a nota e a registra no histórico do painel.
    pub(crate) fn go_to_note(
        &mut self,
        path: &VaultPath,
        split: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let from = self.leaving(cx);
        self.open_note(path, split, window, cx);
        self.record_visit(from, path, cx);
    }

    /// A nota em foco e o cursor dela, antes de sair para outra.
    pub(crate) fn leaving(&self, cx: &App) -> Option<(VaultPath, usize)> {
        let note = self.active_note()?;
        Some((
            note.path.clone(),
            note.view.read(cx).editor().read(cx).cursor(),
        ))
    }

    /// Registra a ida de `from` para `to`, se `to` é mesmo a nota em foco.
    pub(crate) fn record_visit(
        &mut self,
        from: Option<(VaultPath, usize)>,
        to: &VaultPath,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = self.active_path() else {
            return;
        };
        if shown.as_str().to_lowercase() != to.as_str().to_lowercase() {
            return;
        }
        let history = self.panes.history_mut();
        let (from, cursor) = from.unzip();
        // A nota de onde se sai precisa ser a entrada atual, para guardar o cursor.
        if let Some(from) = from.filter(|from| history.current() != Some(from)) {
            history.visit(from, 0);
        }
        history.visit(shown, cursor.unwrap_or(0));
        self.remember_session(cx);
    }

    pub(crate) fn nav_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.step_history(History::back, window, cx);
    }

    pub(crate) fn nav_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.step_history(History::forward, window, cx);
    }

    /// Salta para a entrada `index` da pilha (menu de voltar e avançar).
    pub fn nav_jump(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        // Uma tentativa só: uma entrada que sumiu não pode repetir para sempre.
        let mut pending = true;
        self.step_history(
            move |history, cursor| {
                std::mem::take(&mut pending)
                    .then(|| history.jump(index, cursor))
                    .flatten()
            },
            window,
            cx,
        );
    }

    /// Anda na pilha, pulando o que não existe mais, e mostra a nota no lugar da
    /// aba ativa (ou na aba que já a tem), sem registrar uma visita nova.
    fn step_history(
        &mut self,
        mut step: impl FnMut(&mut History, usize) -> Option<Visit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(fs) = self.fs(cx) else { return };
        let cursor = self.leaving(cx).map_or(0, |(_, cursor)| cursor);
        let target = loop {
            match step(self.panes.history_mut(), cursor) {
                Some(visit) if fs.absolute(&visit.path).is_ok_and(|full| full.is_file()) => {
                    break visit;
                }
                Some(_) => {}
                None => return,
            }
        };
        let current = self
            .panes
            .active()
            .filter(|tab| matches!(tab.content, Content::Note(_)))
            .map(|tab| tab.id);
        let ids = current.into_iter().collect();
        self.with_saved(
            ids,
            window,
            cx,
            Box::new(move |this, window, cx| this.show_visit(current, target, window, cx)),
        );
    }

    fn show_visit(
        &mut self,
        current: Option<u64>,
        visit: Visit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self
            .panes
            .position(|tab| tab.note().is_some_and(|note| note.path == visit.path));
        match current {
            Some(id) if open.is_none() && !self.is_pinned_tab(id) => {
                self.replace_tab(id, &visit.path, window, cx)
            }
            _ => self.open_note(&visit.path, false, window, cx),
        }
        if self.active_path().as_ref() == Some(&visit.path) {
            let at = self.clamped(visit.cursor);
            self.reveal_in_active(at..at, window, cx);
        }
        self.remember_session(cx);
    }

    /// `cursor` dentro do texto da nota em foco, num limite de caractere.
    fn clamped(&self, cursor: usize) -> usize {
        let text = self.active_text().unwrap_or("");
        (0..=cursor.min(text.len()))
            .rev()
            .find(|at| text.is_char_boundary(*at))
            .unwrap_or(0)
    }
}
