//! O teclado nos resultados dos blocos: cada item é uma parada de foco; Enter
//! abre a nota, Espaço marca a tarefa, as setas andam entre os itens e Esc
//! devolve o foco ao editor.

use std::time::Duration;

use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::QueryBlocks;
use crate::views::edit::TaskKey;

/// Quanto o pedido de foco espera o desenho de um item.
const EXPIRY: Duration = Duration::from_millis(500);

/// O que Enter e Espaço fazem num item.
#[derive(Clone, Default)]
pub(super) struct Actions {
    /// A nota e a linha que Enter abre.
    pub open: Option<(VaultPath, usize)>,
    /// A tarefa que Espaço marca.
    pub toggle: Option<TaskKey>,
}

/// A identidade de um item: a linguagem do bloco, o corpo e a posição.
pub(super) type RowId = (&'static str, String, usize);

impl QueryBlocks {
    /// Leva o foco ao primeiro item que for desenhado, no bloco que estiver à
    /// vista; o editor é refeito para o desenho acontecer.
    pub fn focus_results(&mut self, cx: &mut Context<Self>) {
        self.focus_pending = true;
        // Sem bloco à vista, o pedido não pode esperar um bloco de outra nota.
        self.focus_expiry = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(EXPIRY).await;
            this.update(cx, |this, _| this.focus_pending = false).ok();
        }));
        cx.notify();
    }

    /// O foco do item `id`; o primeiro item desenhado o recebe se foi pedido.
    pub(super) fn row_focus(
        &mut self,
        id: RowId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FocusHandle {
        let first = id.2 == 0;
        let handle = match self.focus.get(&id) {
            Some(handle) => handle.clone(),
            None => {
                let handle = cx.focus_handle().tab_stop(true);
                self.focus.insert(id, handle.clone());
                handle
            }
        };
        if first && std::mem::take(&mut self.focus_pending) {
            let target = handle.clone();
            window.defer(cx, move |window, cx| window.focus(&target, cx));
        }
        handle
    }

    /// As teclas de um item.
    pub(super) fn row_keys(
        &self,
        id: RowId,
        actions: Actions,
        cx: &mut Context<Self>,
    ) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            let handled = match event.keystroke.key.as_str() {
                "enter" => this.open_row(&actions, window, cx),
                "space" => this.toggle_row(&actions, window, cx),
                "down" => this.move_focus(&id, 1, window, cx),
                "up" => this.move_focus(&id, -1, window, cx),
                "escape" => this.leave_results(window, cx),
                _ => false,
            };
            if handled {
                cx.stop_propagation();
            }
        })
    }

    fn open_row(&mut self, actions: &Actions, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((path, line)) = &actions.open else {
            return false;
        };
        let opened = self.workspace.update(cx, |workspace, cx| {
            workspace.open_line(path, *line, None, window, cx)
        });
        opened.is_ok()
    }

    fn toggle_row(
        &mut self,
        actions: &Actions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(key) = &actions.toggle else {
            return false;
        };
        self.toggle_task(key, window, cx);
        true
    }

    /// Passa o foco ao item vizinho do mesmo bloco, se houver.
    fn move_focus(
        &mut self,
        id: &RowId,
        step: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(at) = id.2.checked_add_signed(step) else {
            return true;
        };
        if let Some(handle) = self.focus.get(&(id.0, id.1.clone(), at)) {
            window.focus(handle, cx);
        }
        true
    }

    fn leave_results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.workspace
            .update(cx, |workspace, cx| workspace.focus_active(window, cx))
            .is_ok()
    }
}
