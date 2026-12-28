//! Abas fixadas: alfinete, fechamento em lote e o menu de contexto da aba.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use super::Workspace;
use super::tabs::Tab;
use crate::i18n::t;

/// O que o menu da aba precisa saber para habilitar ou não cada item.
struct TabState {
    pinned: bool,
    has_right: bool,
    can_split: bool,
}

/// O menu de contexto da aba `id`, montado quando é aberto.
pub(super) fn tab_menu(
    workspace: WeakEntity<Workspace>,
    id: u64,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, cx| {
        let Some(state) = workspace.read_with(cx, |this, _| this.tab_state(id)).ok() else {
            return menu;
        };
        let item =
            |label: &str,
             disabled: bool,
             run: fn(&mut Workspace, u64, &mut Window, &mut Context<Workspace>)| {
                let workspace = workspace.clone();
                PopupMenuItem::new(t(label))
                    .disabled(disabled)
                    .on_click(move |_, window, cx| {
                        workspace
                            .update(cx, |this, cx| run(this, id, window, cx))
                            .ok();
                    })
            };
        let pin = if state.pinned {
            "menu.unpin_tab"
        } else {
            "menu.pin_tab"
        };
        let menu = menu
            .item(item(pin, false, Workspace::toggle_pin_tab))
            .item(item("menu.close_tab", false, Workspace::close_tab))
            .item(item("cmd.tab_close_others", false, Workspace::close_others))
            .item(item(
                "cmd.tab_close_right",
                !state.has_right,
                Workspace::close_right,
            ))
            .item(item(
                "cmd.tab_split",
                !state.can_split,
                Workspace::split_tab,
            ));
        let Some(workspace) = workspace.upgrade() else {
            return menu;
        };
        let note = workspace.read(cx).tab(id).and_then(Tab::note);
        match note.and_then(|note| note.custom.as_ref()) {
            Some(custom) => custom.tab_menu(menu, cx),
            None => menu,
        }
    }
}

impl Workspace {
    pub(crate) fn is_pinned_tab(&self, id: u64) -> bool {
        self.panes
            .position(|tab| tab.id == id)
            .is_some_and(|(pane, index)| self.panes.is_pinned(pane, index))
    }

    pub(crate) fn active_tab_pinned(&self) -> bool {
        self.panes
            .active()
            .is_some_and(|tab| self.is_pinned_tab(tab.id))
    }

    fn tab_state(&self, id: u64) -> TabState {
        let (pane, index) = self.panes.position(|tab| tab.id == id).unwrap_or_default();
        TabState {
            pinned: self.panes.is_pinned(pane, index),
            has_right: !self.panes.unpinned_right_of(pane, index).is_empty(),
            can_split: self
                .panes
                .panes()
                .get(pane)
                .is_some_and(|pane| pane.items.len() > 1),
        }
    }

    /// Dividir pelo menu: a aba clicada vai para o painel novo.
    fn split_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((pane, index)) = self.panes.position(|tab| tab.id == id) {
            self.activate_tab(pane, index, window, cx);
            self.split_right(window, cx);
        }
    }

    pub(crate) fn toggle_pin_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((pane, index)) = self.panes.position(|tab| tab.id == id) {
            self.panes.toggle_pin(pane, index);
            self.after_tab_change(window, cx);
        }
    }

    pub(crate) fn toggle_pin_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.panes.active().map(|tab| tab.id) {
            self.toggle_pin_tab(id, window, cx);
        }
    }

    pub(crate) fn close_others(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.close_unpinned(id, window, cx, |panes, pane, index| {
            panes.unpinned_others(pane, index)
        });
    }

    pub(crate) fn close_right(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.close_unpinned(id, window, cx, |panes, pane, index| {
            panes.unpinned_right_of(pane, index)
        });
    }

    pub(crate) fn close_others_of_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.panes.active().map(|tab| tab.id) {
            self.close_others(id, window, cx);
        }
    }

    pub(crate) fn close_right_of_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.panes.active().map(|tab| tab.id) {
            self.close_right(id, window, cx);
        }
    }

    fn close_unpinned(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
        pick: fn(&super::panes::Panes<super::tabs::Tab>, usize, usize) -> Vec<usize>,
    ) {
        let Some((pane, index)) = self.panes.position(|tab| tab.id == id) else {
            return;
        };
        let ids: Vec<u64> = pick(&self.panes, pane, index)
            .into_iter()
            .filter_map(|at| self.panes.get(pane, at).map(|tab| tab.id))
            .collect();
        let closing = ids.clone();
        self.with_saved(
            ids,
            window,
            cx,
            Box::new(move |this, window, cx| this.drop_tabs(&closing, window, cx)),
        );
    }
}
