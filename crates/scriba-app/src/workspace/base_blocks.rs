//! Blocos ```` ```base ```` dentro de uma nota: cada um é uma tabela viva, uma
//! `BaseView` por (aba, corpo), descartada quando o bloco ou a aba some.

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::index::VaultIndex;
use super::store::VaultStore;
use crate::editor::{CodeBlock, MarkdownEditor};
use crate::views::base::BaseView;

/// A altura da tabela dentro do texto.
const HEIGHT: f32 = 320.0;

struct Entry {
    view: Entity<BaseView>,
    /// Vem de um embed: o corpo não está no texto da aba.
    embedded: bool,
    /// O arquivo do embed; um corpo novo do mesmo arquivo substitui o antigo.
    origin: Option<VaultPath>,
}

/// Uma por janela; blocos de mesmo texto na mesma aba compartilham a tabela. O desenho de cada bloco `base` de cada editor sai daqui.
pub struct BaseBlocks {
    workspace: WeakEntity<Workspace>,
    index: Entity<VaultIndex>,
    store: Entity<VaultStore>,
    views: HashMap<(u64, String), Entry>,
}

impl BaseBlocks {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        index: Entity<VaultIndex>,
        store: Entity<VaultStore>,
    ) -> Self {
        Self {
            workspace,
            index,
            store,
            views: HashMap::new(),
        }
    }

    /// Quantas tabelas estão guardadas. Para os testes.
    pub fn len(&self) -> usize {
        self.views.len()
    }

    pub fn is_empty(&self) -> bool {
        self.views.is_empty()
    }

    /// A tabela do bloco `body` da aba `tab`. Para os testes.
    pub fn view(&self, tab: u64, body: &str) -> Option<Entity<BaseView>> {
        let entry = self.views.get(&(tab, body.to_owned()))?;
        Some(entry.view.clone())
    }

    /// Descarta as tabelas de abas que não existem mais.
    pub fn keep_tabs(&mut self, tabs: &[u64]) {
        self.views.retain(|(tab, _), _| tabs.contains(tab));
    }

    /// Descarta as tabelas da aba `tab` cujo bloco saiu do `text`.
    pub fn keep_blocks(&mut self, tab: u64, text: &str) {
        self.views
            .retain(|(owner, body), entry| *owner != tab || entry.embedded || text.contains(body));
    }

    fn table(
        &mut self,
        tab: u64,
        block: &CodeBlock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = (tab, block.body.clone());
        if block.origin.as_ref().is_some_and(VaultPath::is_base) {
            // O `.base` mudou: a tabela do corpo antigo não é mais desenhada.
            // Só vale para `.base`, cujo corpo é o arquivo inteiro; uma nota
            // embutida pode ter vários blocos, e os de corpo antigo ficam até
            // a aba fechar (`keep_blocks` mantém os embutidos).
            self.views.retain(|(owner, body), entry| {
                *owner != tab || *body == key.1 || entry.origin != block.origin
            });
        }
        let entry = self.views.entry(key).or_insert_with(|| {
            let (index, store) = (self.index.clone(), self.store.clone());
            let (text, workspace) = (block.body.clone(), self.workspace.clone());
            Entry {
                view: cx.new(|cx| BaseView::fixed(text, index, workspace, store, window, cx)),
                embedded: block.origin.is_some(),
                origin: block.origin.clone(),
            }
        });
        let view = entry.view.clone();
        view.update(cx, |view, _| view.set_interactive(block.interactive));
        // O clique fica na tabela: sem isso o editor toma o foco e revela o YAML.
        div()
            .h(px(HEIGHT))
            .debug_selector(|| "base-block".to_string())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(view)
            .into_any_element()
    }
}

/// Liga o desenho dos blocos `base` do editor da aba `tab`.
pub(crate) fn install(
    blocks: &Entity<BaseBlocks>,
    tab: u64,
    editor: &Entity<MarkdownEditor>,
    cx: &mut App,
) {
    let source = blocks.clone();
    editor.update(cx, |editor, _| {
        let renderer = Rc::new(
            move |block: &CodeBlock, window: &mut Window, cx: &mut App| {
                source.update(cx, |blocks, cx| blocks.table(tab, block, window, cx))
            },
        );
        editor.set_code_renderer("base", renderer);
    });
}
