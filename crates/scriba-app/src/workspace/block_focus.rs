//! O teclado nos resultados dos blocos: cada item é uma parada de foco; Enter
//! abre a nota, Espaço marca o item, as setas andam entre os itens e Esc
//! devolve o foco ao editor.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;

/// Quanto o pedido de foco espera o desenho de um item.
const EXPIRY: Duration = Duration::from_millis(500);

/// Marca ou desmarca o item.
pub type Toggle = Rc<dyn Fn(&mut Window, &mut App)>;

/// O que Enter e Espaço fazem num item.
#[derive(Clone, Default)]
pub struct RowActions {
    /// A nota e a linha que Enter abre.
    pub open: Option<(VaultPath, usize)>,
    /// O que Espaço faz.
    pub toggle: Option<Toggle>,
}

/// A identidade de um item: a linguagem do bloco, o corpo e a posição.
pub type RowId = (&'static str, String, usize);

/// O ouvinte de teclas de um item.
pub type RowKeys = Box<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

/// Um por janela, comum a todos os blocos.
pub struct BlockFocus {
    workspace: WeakEntity<Workspace>,
    /// Os focos dos itens já desenhados.
    focus: HashMap<RowId, FocusHandle>,
    /// Falta dar o foco ao primeiro item que o editor desenhar.
    focus_pending: bool,
    focus_expiry: Option<Task<()>>,
}

impl BlockFocus {
    pub(super) fn new(workspace: WeakEntity<Workspace>) -> Self {
        Self {
            workspace,
            focus: HashMap::new(),
            focus_pending: false,
            focus_expiry: None,
        }
    }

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

    /// Esquece os focos dos blocos `language`, cujo cache recomeçou.
    pub fn forget(&mut self, language: &str) {
        self.focus.retain(|id, _| id.0 != language);
    }

    /// Esquece os focos de todos os itens: os blocos vão ser refeitos.
    pub(super) fn clear(&mut self) {
        self.focus.clear();
    }

    /// O foco e as teclas do item `id`.
    pub fn row(
        &mut self,
        id: RowId,
        actions: RowActions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (FocusHandle, RowKeys) {
        let focus = self.row_focus(id.clone(), window, cx);
        (focus, self.row_keys(id, actions, cx))
    }

    /// O foco do item `id`; o primeiro item desenhado o recebe se foi pedido.
    fn row_focus(&mut self, id: RowId, window: &mut Window, cx: &mut Context<Self>) -> FocusHandle {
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
    fn row_keys(&self, id: RowId, actions: RowActions, cx: &mut Context<Self>) -> RowKeys {
        Box::new(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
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
        }))
    }

    fn open_row(
        &mut self,
        actions: &RowActions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((path, line)) = &actions.open else {
            return false;
        };
        let opened = self.workspace.update(cx, |workspace, cx| {
            workspace.open_line(path, *line, None, window, cx)
        });
        opened.is_ok()
    }

    fn toggle_row(&mut self, actions: &RowActions, window: &mut Window, cx: &mut App) -> bool {
        let Some(toggle) = &actions.toggle else {
            return false;
        };
        toggle(window, cx);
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
