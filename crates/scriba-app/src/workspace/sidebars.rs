use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::panels::{PanelContext, Placement, ViewRegistry};
use super::{Workspace, views};

impl Workspace {
    /// A vista mostrada na barra lateral esquerda.
    pub fn left_view(&self) -> &'static str {
        self.left_view
    }

    /// A vista registrada `id`, construída na primeira vez.
    pub(super) fn view(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyView> {
        let spec = cx.global::<ViewRegistry>().get(id)?;
        if let Some(view) = self.views.get(spec.id) {
            return Some(view.clone());
        }
        let context = PanelContext {
            workspace: cx.weak_entity(),
            vault: self.vault.clone(),
            index: self.index.clone(),
            store: self.store.clone(),
        };
        let before = window.focused(cx);
        let view = (spec.build)(&context, window, cx);
        if let Some(focus) = window.focused(cx)
            && before.as_ref() != Some(&focus)
        {
            self.view_focus.insert(spec.id, focus);
        }
        self.views.insert(spec.id, view.clone());
        Some(view)
    }

    /// Mostra uma vista registrada, onde quer que ela more.
    pub fn open_view(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(spec) = cx.global::<ViewRegistry>().get(id) else {
            return;
        };
        match spec.placement {
            Placement::Left => {
                self.left_view = spec.id;
                self.left_open = true;
            }
            Placement::Right => {
                self.right_view = Some(spec.id);
                self.right_open = true;
            }
            Placement::Main => self.open_view_tab(spec.id, window, cx),
        }
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.left_open = !self.left_open;
        cx.notify();
    }

    /// A vista do painel direito, se ele está aberto.
    pub fn open_right_view(&self) -> Option<&'static str> {
        self.right_view.filter(|_| self.right_open)
    }

    pub fn toggle_right_sidebar(&mut self, cx: &mut Context<Self>) {
        self.right_open = !self.right_open;
        cx.notify();
    }

    /// Menções sem link calculadas pelo painel de backlinks (para os testes).
    pub fn unlinked_mention_count(&self, cx: &App) -> usize {
        let view = self.views.get("backlinks");
        let view =
            view.and_then(|view| view.clone().downcast::<views::backlinks::Backlinks>().ok());
        view.map_or(0, |view| view.read(cx).mention_count())
    }

    /// Resolvidos, sem destino e menções do painel de links de saída (para os testes).
    pub fn outgoing_counts(&self, cx: &App) -> (usize, usize, usize) {
        let view = self.views.get("outgoing");
        let view = view.and_then(|view| view.clone().downcast::<views::outgoing::Outgoing>().ok());
        view.map_or((0, 0, 0), |view| view.read(cx).counts())
    }

    /// Abre a busca no vault com o cursor no campo.
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_view("search", window, cx);
        let view = self
            .view("search", window, cx)
            .and_then(|view| view.downcast::<views::search::SearchView>().ok());
        if let Some(view) = view {
            // Depois do desenho que põe o campo na tela.
            window.defer(cx, move |window, cx| {
                view.update(cx, |view, cx| view.focus_input(window, cx));
            });
        }
    }

    /// Põe ou tira a nota dos favoritos do vault.
    pub fn toggle_favorite(&mut self, path: &VaultPath, cx: &mut Context<Self>) {
        if self.fs(cx).is_some() {
            self.store
                .update(cx, |store, cx| store.toggle_favorite(path, cx));
        }
    }

    pub fn toggle_active_favorite(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.active_path() {
            self.toggle_favorite(&path, cx);
        }
    }

    // ----- Comandos -----
}
