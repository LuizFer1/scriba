//! A janela aberta quando um plugin liga ou desliga. O que se lê dos registros
//! a cada desenho (trilho, abas da direita, barra de status) se refaz sozinho;
//! aqui fica o que a janela já tinha montado.

use gpui_kit::*;

use super::Workspace;
use super::panels;
use super::tabs::Content;

impl Workspace {
    /// Chamado quando a preferência de plugins muda.
    pub(super) fn plugins_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_views(window, cx);
        self.after_tab_change(window, cx);
    }

    /// Solta as vistas que saíram: a escolha das barras laterais, o que foi
    /// construído e as abas. O foco que estava numa delas volta para a nota.
    fn drop_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if panels::view(cx, self.left_view).is_none() {
            self.left_view = "files";
        }
        if self
            .right_view
            .is_some_and(|id| panels::view(cx, id).is_none())
        {
            self.right_view = super::sidebars::first_right(cx);
        }
        self.views.retain(|id, _| panels::view(cx, id).is_some());
        self.view_focus
            .retain(|id, _| panels::view(cx, id).is_some());
        let tabs: Vec<u64> = self
            .panes
            .iter()
            .filter(
                |tab| matches!(tab.content, Content::View(id) if panels::view(cx, id).is_none()),
            )
            .map(|tab| tab.id)
            .collect();
        self.drop_tabs(&tabs, window, cx);
    }
}
