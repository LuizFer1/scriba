//! Blocos ```` ```base ```` dentro de uma nota: cada um é uma tabela viva, uma
//! `BaseView` por (aba, corpo), descartada quando o bloco ou a aba some.

use std::cell::OnceCell;
use std::collections::HashMap;

use gpui_kit::*;
use scriba_core::blocks::BlockResult;
use scriba_core::vault::VaultPath;
use scriba_features::bases::{Row, parse, run, sources};

use super::{BaseView, EXTENSION, cell_text, describe};
use scriba_shell::editor::{CodeBlock, MarkdownEditor};
use scriba_shell::plugins::Registrar;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::blocks::{
    BlockContext, BlockExporter, BlockHost, register_blocks, set_renderer, unavailable,
};
use scriba_shell::workspace::index::{IndexData, VaultIndex};
use scriba_shell::workspace::store::VaultStore;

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

/// Cada nota do vault como uma linha de base.
fn rows(data: &IndexData) -> Vec<Row> {
    sources(data)
        .map(|(path, note, meta)| Row::from_note(path, note, meta))
        .collect()
}

/// A tabela do bloco `base`, como o editor a mostraria.
fn export(rows: &[Row], body: &str) -> BlockResult {
    match parse(body).and_then(|base| run(&base, 0, rows)) {
        Ok(view) => BlockResult::Table {
            columns: view
                .columns
                .into_iter()
                .map(|column| column.label)
                .collect(),
            rows: view
                .rows
                .iter()
                .map(|row| row.cells.iter().map(cell_text).collect())
                .collect(),
        },
        Err(error) => BlockResult::Unavailable(describe(&error)),
    }
}

pub fn register(cx: &mut Registrar) {
    register_blocks(cx, |context, cx| {
        Box::new(Host(cx.new(|_| BaseBlocks::new(context))))
    });
}

impl BaseBlocks {
    fn new(context: &BlockContext) -> Self {
        let panel = &context.panel;
        Self {
            workspace: panel.workspace.clone(),
            index: panel.index.clone(),
            store: panel.store.clone(),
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
        let whole_file = |path: &VaultPath| path.has_extension(EXTENSION);
        if block.origin.as_ref().is_some_and(whole_file) {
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

struct Host(Entity<BaseBlocks>);

impl BlockHost for Host {
    fn install(&self, tab: u64, editor: &Entity<MarkdownEditor>, cx: &mut App) {
        editor.update(cx, |editor, _| {
            set_renderer(editor, "base", &self.0, move |blocks, block, window, cx| {
                blocks.table(tab, block, window, cx)
            });
        });
    }

    fn keep_tabs(&self, tabs: &[u64], cx: &mut App) {
        self.0.update(cx, |blocks, _| blocks.keep_tabs(tabs));
    }

    fn text_changed(&self, tab: u64, text: &str, cx: &mut App) {
        self.0.update(cx, |blocks, _| blocks.keep_blocks(tab, text));
    }

    fn exporters<'a>(&self, cx: &'a App) -> Vec<(&'static str, BlockExporter<'a>)> {
        let index = self.0.read(cx).index.read(cx);
        let cache = OnceCell::new();
        let base = move |body: &str, _: &VaultPath| {
            if index.is_ready() {
                export(cache.get_or_init(|| rows(&index.data())), body)
            } else {
                unavailable()
            }
        };
        vec![("base", Box::new(base))]
    }

    fn entity(&self) -> AnyEntity {
        self.0.clone().into_any()
    }
}
