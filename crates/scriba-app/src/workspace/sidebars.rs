use gpui_kit::*;
use scriba_core::vault::VaultPath;

use crate::settings::VaultSession;
use crate::theme::metrics::RIGHT_PANEL_AUTO_WIDTH;

use super::panels::{PanelContext, Placement, ViewRegistry};
use super::{Workspace, views};

/// A primeira vista do painel direito, a que ele mostra sem escolha.
fn first_right(cx: &App) -> Option<&'static str> {
    super::rail::views(Placement::Right, cx)
        .first()
        .map(|spec| spec.id)
}

impl Workspace {
    /// A barra lateral esquerda está aberta.
    pub fn left_open(&self) -> bool {
        self.left_open
    }

    /// A barra lateral direita está aberta.
    pub fn right_open(&self) -> bool {
        self.right_open
    }

    /// O painel direito aparece: aberto e fora do modo avulso, que o canvas
    /// desenha sem ele.
    pub(super) fn shows_right(&self, cx: &App) -> bool {
        self.right_open && !self.vault.read(cx).mode.is_standalone()
    }

    /// Quantos painéis de abas há.
    pub fn pane_count(&self) -> usize {
        self.panes.panes().len()
    }

    /// Devolve as barras como a sessão as guardou; vista desconhecida usa o
    /// padrão e uma vista da esquerda não vai para o painel direito. O painel
    /// direito aberto volta aberto, com a vista dele ou a primeira.
    pub(super) fn restore_sidebars(&mut self, session: &VaultSession, cx: &Context<Self>) {
        let registry = cx.global::<ViewRegistry>();
        let left = registry
            .get(&session.left_view)
            .filter(|spec| spec.placement == Placement::Left);
        let right = session
            .right_view
            .as_deref()
            .and_then(|id| registry.get(id))
            .filter(|spec| spec.placement == Placement::Right);
        self.left_open = session.left_open;
        self.left_view = left.map_or("files", |spec| spec.id);
        self.right_auto = session.right_open.is_none();
        self.right_open = session.right_open.unwrap_or(false);
        self.right_view = right
            .map(|spec| spec.id)
            .or_else(|| self.right_open.then(|| first_right(cx)).flatten());
    }

    /// A vista mostrada na barra lateral esquerda.
    pub fn left_view(&self) -> &'static str {
        self.left_view
    }

    /// O que uma vista construída nesta janela recebe.
    pub(super) fn panel_context(&self, cx: &Context<Self>) -> PanelContext {
        PanelContext {
            workspace: cx.weak_entity(),
            vault: self.vault.clone(),
            index: self.index.clone(),
            store: self.store.clone(),
        }
    }

    /// A vista registrada `id`, construída na primeira vez.
    pub fn view(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyView> {
        let spec = cx.global::<ViewRegistry>().get(id)?;
        if let Some(view) = self.views.get(spec.id) {
            return Some(view.clone());
        }
        let context = self.panel_context(cx);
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
                self.right_auto = false;
            }
            Placement::Main => self.open_view_tab(spec.id, window, cx),
        }
        self.remember_session(cx);
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.left_open = !self.left_open;
        self.remember_session(cx);
        cx.notify();
    }

    /// Sem escolha do usuário, o painel direito abre só em janela larga e com
    /// uma nota aberta.
    pub(super) fn follow_window_width(&mut self, window: &Window) {
        if self.right_auto {
            self.right_open = window.viewport_size().width >= px(RIGHT_PANEL_AUTO_WIDTH)
                && self.active_note().is_some();
        }
    }

    /// A vista do painel direito, se ele está aberto.
    pub fn open_right_view(&self) -> Option<&'static str> {
        self.right_view.filter(|_| self.right_open)
    }

    pub fn toggle_right_sidebar(&mut self, cx: &mut Context<Self>) {
        self.right_open = !self.right_open;
        // Aberto pela barra, guarda a vista que aparece, para a sessão.
        if self.right_open && self.right_view.is_none() {
            self.right_view = first_right(cx);
        }
        self.right_auto = false;
        self.remember_session(cx);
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
        if self.fs(cx).is_some() && !self.vault.read(cx).mode.is_standalone() {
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
