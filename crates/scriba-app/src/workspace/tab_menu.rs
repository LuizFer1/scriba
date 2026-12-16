//! Abas fixadas: alfinete e fechamento em lote.

use gpui_kit::*;

use super::Workspace;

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
