//! Resultado dos blocos ```` ```query ````: a consulta roda no segundo plano
//! sobre um instantâneo do índice de busca, e o desenho só lê o cache.

use scriba_shell::theme::metrics::TextCaption as _;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::blocks::BlockResult;
use scriba_core::search::{SearchHit, SearchIndex, block_query};
use scriba_core::vault::{ExcludedFolders, VaultPath};

use scriba_shell::editor::{CodeBlock, MarkdownEditor};
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::block_focus::{BlockFocus, RowActions};
use scriba_shell::workspace::blocks::{
    BlockContext, BlockExporter, BlockHost, register_blocks, set_renderer, unavailable,
};
use scriba_shell::workspace::file_kinds::{FileKinds, file_kinds};
use scriba_shell::workspace::index::VaultIndex;
use scriba_shell::workspace::store::VaultStore;

const SHOWN: usize = 50;
/// Corpos guardados; passando disso o cache recomeça.
const CACHED: usize = 100;

struct Outcome {
    warnings: Vec<String>,
    /// Até [`SHOWN`] notas.
    hits: Vec<SearchHit>,
    more: usize,
}

struct Entry {
    outcome: Option<Rc<Outcome>>,
    /// A revisão do índice que a consulta (pronta ou em andamento) enxergou.
    revision: u64,
    _task: Task<()>,
}

enum State {
    Indexing,
    Loading,
    Ready(Rc<Outcome>),
}

/// Uma por janela; o desenho de cada bloco `query` de cada editor sai daqui.
pub struct QueryBlocks {
    workspace: WeakEntity<Workspace>,
    index: Entity<VaultIndex>,
    store: Entity<VaultStore>,
    focus: Entity<BlockFocus>,
    cache: HashMap<String, Entry>,
    excluded: Vec<String>,
    seen: u64,
    _subscriptions: Vec<Subscription>,
}

fn run(search: &SearchIndex, body: &str, excluded: &ExcludedFolders) -> Outcome {
    let block = block_query(body);
    let mut hits = search.search(&block.query, usize::MAX, |path| !excluded.contains(path));
    let more = hits.len().saturating_sub(SHOWN);
    hits.truncate(SHOWN);
    Outcome {
        warnings: block.warnings,
        hits,
        more,
    }
}

/// As notas do bloco `query`, como o editor as mostraria.
fn export(
    search: &SearchIndex,
    body: &str,
    excluded: &ExcludedFolders,
    kinds: &FileKinds,
) -> BlockResult {
    let outcome = run(search, body, excluded);
    let titles = outcome.hits.iter();
    let titles = titles.map(|hit| kinds.display_name(&hit.path).to_owned());
    BlockResult::Notes(titles.collect())
}

pub fn register(cx: &mut Registrar) {
    register_blocks(cx, |context, cx| {
        Box::new(Host(cx.new(|cx| QueryBlocks::new(context, cx))))
    });
}

impl QueryBlocks {
    fn new(context: &BlockContext, cx: &mut Context<Self>) -> Self {
        let panel = &context.panel;
        let (index, store) = (panel.index.clone(), panel.store.clone());
        let subscriptions = vec![
            cx.observe(&index, |this, index, cx| {
                let revision = index.read(cx).revision();
                if revision != this.seen {
                    this.seen = revision;
                    cx.notify();
                }
            }),
            cx.observe(&store, |this, store, cx| {
                let excluded = &store.read(cx).config().excluded_folders;
                if *excluded != this.excluded {
                    this.excluded = excluded.clone();
                    this.cache.clear();
                    this.forget_focus(cx);
                    cx.notify();
                }
            }),
            // Um pedido de foco só é atendido pelo desenho de um item.
            cx.observe(&context.focus, |_, _, cx| cx.notify()),
        ];
        // Um hóspede criado com o vault já aberto não veria o store mudar.
        let excluded = store.read(cx).config().excluded_folders.clone();
        Self {
            workspace: panel.workspace.clone(),
            index,
            store,
            focus: context.focus.clone(),
            cache: HashMap::new(),
            excluded,
            seen: 0,
            _subscriptions: subscriptions,
        }
    }

    fn forget_focus(&self, cx: &mut Context<Self>) {
        self.focus.update(cx, |focus, _| focus.forget("query"));
    }

    /// Os caminhos das notas mostradas para `body`, se a consulta já terminou.
    pub fn shown(&self, body: &str) -> Option<Vec<String>> {
        let outcome = self.cache.get(body)?.outcome.as_ref()?;
        Some(
            outcome
                .hits
                .iter()
                .map(|hit| hit.path.to_string())
                .collect(),
        )
    }

    /// Começa a consulta de `body` se o cache não a tem para o índice de agora.
    /// O resultado antigo continua à vista até o novo chegar.
    fn request(&mut self, body: &str, cx: &mut Context<Self>) {
        let revision = self.index.read(cx).revision();
        if self.cache.get(body).is_some_and(|e| e.revision == revision) {
            return;
        }
        if self.cache.len() >= CACHED {
            self.cache.clear();
            self.forget_focus(cx);
        }
        let previous = self.cache.remove(body).and_then(|entry| entry.outcome);
        let search = self.index.read(cx).data().search.clone();
        let excluded = ExcludedFolders::new(&self.excluded);
        let key = body.to_owned();
        let owned = key.clone();
        let task = cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { run(&search, &owned, &excluded) })
                .await;
            this.update(cx, |this, cx| {
                if let Some(entry) = this.cache.get_mut(&key) {
                    entry.outcome = Some(Rc::new(outcome));
                }
                cx.notify();
            })
            .ok();
        });
        let entry = Entry {
            outcome: previous,
            revision,
            _task: task,
        };
        self.cache.insert(body.to_owned(), entry);
    }

    fn state(&mut self, body: &str, cx: &mut Context<Self>) -> State {
        if !self.index.read(cx).is_ready() {
            return State::Indexing;
        }
        self.request(body, cx);
        match self.cache.get(body).and_then(|entry| entry.outcome.clone()) {
            Some(outcome) => State::Ready(outcome),
            None => State::Loading,
        }
    }

    fn view(
        &mut self,
        block: &CodeBlock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let status = |key: &str| div().text_color(muted).child(t(key)).into_any_element();
        let outcome = match self.state(&block.body, cx) {
            State::Indexing => return status("query.indexing"),
            State::Loading => return status("query.loading"),
            State::Ready(outcome) => outcome,
        };
        let color = cx.theme().warning;
        let warnings: Vec<_> = outcome
            .warnings
            .iter()
            .enumerate()
            .map(|(index, operator)| {
                let text = tf("query.warning", &[("operator", operator)]);
                div()
                    .debug_selector(move || format!("query-warning-{index}"))
                    .text_caption()
                    .text_color(color)
                    .child(text)
                    .into_any_element()
            })
            .collect();
        let rows: Vec<_> = outcome
            .hits
            .iter()
            .enumerate()
            .map(|(index, hit)| self.hit_row(index, hit, block, window, cx))
            .collect();
        let tail = if outcome.hits.is_empty() {
            Some(status("query.empty"))
        } else {
            (outcome.more > 0).then(|| {
                let count = outcome.more.to_string();
                let text = tf("query.more", &[("count", &count)]);
                div()
                    .text_caption()
                    .text_color(muted)
                    .child(text)
                    .into_any_element()
            })
        };
        div()
            .v_flex()
            .gap_1()
            .children(warnings)
            .children(rows)
            .children(tail)
            .into_any_element()
    }

    fn hit_row(
        &mut self,
        index: usize,
        hit: &SearchHit,
        block: &CodeBlock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let interactive = block.interactive;
        let id = ("query", block.body.clone(), index);
        let actions = RowActions {
            open: Some((hit.path.clone(), hit.line)),
            toggle: None,
        };
        let (focus, keys) = self
            .focus
            .update(cx, |focus, cx| focus.row(id, actions, window, cx));
        let theme = cx.theme();
        let (hover, ring) = (theme.accent, theme.ring);
        let (path, line) = (hit.path.clone(), hit.line);
        let workspace = self.workspace.clone();
        let snippet = hit.snippet.lines().next().unwrap_or_default().to_owned();
        div()
            .id(("query-hit", index))
            .debug_selector(move || format!("query-hit-{index}"))
            .v_flex()
            .px_2()
            .py_0p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.transparent)
            .when(interactive, |row| {
                row.track_focus(&focus)
                    .on_key_down(keys)
                    .focus(move |style| style.border_color(ring).bg(hover))
            })
            .child(
                div()
                    .font_semibold()
                    .child(file_kinds(cx).display_name(&hit.path).to_owned()),
            )
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(snippet),
            )
            .when(interactive, |row| {
                row.cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(move |_, window, cx| {
                        workspace
                            .update(cx, |workspace, cx| {
                                workspace.open_line(&path, line, None, window, cx)
                            })
                            .ok();
                    })
            })
            .into_any_element()
    }
}

struct Host(Entity<QueryBlocks>);

impl BlockHost for Host {
    /// O editor se refaz quando um resultado chega.
    fn install(&self, _: u64, editor: &Entity<MarkdownEditor>, cx: &mut App) {
        editor.update(cx, |editor, cx| {
            set_renderer(editor, "query", &self.0, QueryBlocks::view);
            cx.observe(&self.0, |editor, _, cx| editor.refresh_code_views(cx))
                .detach();
        });
    }

    fn exporters<'a>(&self, cx: &'a App) -> Vec<(&'static str, BlockExporter<'a>)> {
        let blocks = self.0.read(cx);
        let index = blocks.index.read(cx);
        let config = blocks.store.read(cx).config();
        let excluded = ExcludedFolders::new(&config.excluded_folders);
        let kinds = file_kinds(cx);
        let query = move |body: &str, _: &VaultPath| {
            if index.is_ready() {
                export(&index.data().search, body, &excluded, &kinds)
            } else {
                unavailable()
            }
        };
        vec![("query", Box::new(query))]
    }

    fn entity(&self) -> AnyEntity {
        self.0.clone().into_any()
    }
}
