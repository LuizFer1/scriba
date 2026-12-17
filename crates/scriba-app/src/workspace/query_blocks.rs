//! Resultado dos blocos ```` ```query ````: a consulta roda no segundo plano
//! sobre um instantâneo do índice de busca, e o desenho só lê o cache.

use crate::theme::metrics::TextCaption as _;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::search::{SearchHit, block_query};
use scriba_core::vault::ExcludedFolders;

use super::Workspace;
use super::index::VaultIndex;
use super::store::VaultStore;
use crate::editor::{CodeBlock, MarkdownEditor};
use crate::i18n::{t, tf};

mod focus;
pub(super) mod tasks;

const SHOWN: usize = 50;
/// Corpos guardados; passando disso o cache recomeça.
const CACHED: usize = 100;

pub(super) struct Outcome {
    warnings: Vec<String>,
    /// Até [`SHOWN`] notas.
    pub(super) hits: Vec<SearchHit>,
    more: usize,
}

struct Entry<T = Outcome> {
    outcome: Option<Rc<T>>,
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
    cache: HashMap<String, Entry>,
    tasks: tasks::TaskResults,
    excluded: Vec<String>,
    seen: u64,
    /// Os focos dos itens já desenhados.
    focus: HashMap<focus::RowId, FocusHandle>,
    /// Falta dar o foco ao primeiro item que o editor desenhar.
    focus_pending: bool,
    focus_expiry: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

pub(super) fn run(
    search: &scriba_core::search::SearchIndex,
    body: &str,
    excluded: &ExcludedFolders,
) -> Outcome {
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

impl QueryBlocks {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        index: Entity<VaultIndex>,
        store: Entity<VaultStore>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = vec![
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
                    this.tasks.clear();
                    this.focus.clear();
                    cx.notify();
                }
            }),
        ];
        let tasks = tasks::TaskResults::new(cx, &mut subscriptions);
        Self {
            workspace,
            index,
            cache: HashMap::new(),
            tasks,
            excluded: Vec::new(),
            seen: 0,
            focus: HashMap::new(),
            focus_pending: false,
            focus_expiry: None,
            _subscriptions: subscriptions,
        }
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
            self.focus.clear();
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
        let focus = self.row_focus(id.clone(), window, cx);
        let actions = focus::Actions {
            open: Some((hit.path.clone(), hit.line)),
            toggle: None,
        };
        let keys = self.row_keys(id, actions, cx);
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
            .child(div().font_semibold().child(hit.path.stem().to_owned()))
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

/// Liga o desenho dos blocos `query` ao editor, que se refaz quando um
/// resultado chega.
pub(crate) fn install(blocks: &Entity<QueryBlocks>, editor: &Entity<MarkdownEditor>, cx: &mut App) {
    let source = blocks.clone();
    editor.update(cx, |editor, cx| {
        let renderer = Rc::new(
            move |block: &CodeBlock, window: &mut Window, cx: &mut App| {
                source.update(cx, |blocks, cx| blocks.view(block, window, cx))
            },
        );
        editor.set_code_renderer("query", renderer);
        let source = blocks.clone();
        let renderer = Rc::new(
            move |block: &CodeBlock, window: &mut Window, cx: &mut App| {
                source.update(cx, |blocks, cx| blocks.tasks_view(block, window, cx))
            },
        );
        editor.set_code_renderer("tasks", renderer);
        cx.observe(blocks, |editor, _, cx| editor.refresh_code_views(cx))
            .detach();
    });
}
