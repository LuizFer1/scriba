//! Busca no texto de todas as notas. A sintaxe é a de [`scriba_core::search`]:
//! palavras (E), `"frases"`, `tag:#x` e `path:pasta`. Os achados vêm agrupados
//! por nota, uma linha por trecho.

mod render;

use std::collections::BTreeSet;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use scriba_core::search::{LineHit, SearchHit};
use scriba_core::vault::{ExcludedFolders, VaultPath};

use crate::commands::shell::Handler;
use crate::commands::{Command, CommandRegistry};
use crate::i18n::t;
use crate::plugins::Registrar;
use crate::settings::remember_search;
use crate::workspace::Workspace;
use crate::workspace::index::{IndexData, VaultIndex};
use crate::workspace::panels::{PanelContext, Placement, ViewSpec, register_view};
use crate::workspace::store::VaultStore;

pub(crate) fn register(cx: &mut Registrar) {
    register_view(
        cx,
        ViewSpec {
            id: "search",
            title_key: "view.search",
            icon: IconName::Search,
            placement: Placement::Left,
            rail: false,
            build: |context, window, cx| cx.new(|cx| SearchView::new(context, window, cx)).into(),
        },
    );
}

pub(crate) fn register_commands(registry: &mut CommandRegistry<Handler>) {
    registry.register_after(
        "note.merge",
        Command {
            id: "view.search",
            title_key: "cmd.search",
            default_keys: &["ctrl-shift-f"],
            run: open,
        },
    );
}

const LIMIT: usize = 100;
/// Espera sem digitar antes de buscar.
const DELAY: Duration = Duration::from_millis(120);

/// O deslocamento do começo da linha (a partir de 1) no texto indexado.
fn line_offset(data: &IndexData, path: &VaultPath, line: usize) -> usize {
    let content = data.search.content(path).unwrap_or_default();
    content
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(str::len)
        .sum()
}

/// Uma nota achada e as linhas dela que batem.
struct Group {
    hit: SearchHit,
    /// Vazio quando só o nome ou os filtros batem: vale o trecho de `hit`.
    lines: Vec<LineHit>,
}

impl Group {
    /// Os trechos mostrados: as linhas ou, sem elas, o do achado.
    fn snippets(&self) -> usize {
        self.lines.len().max(1)
    }
}

/// Abre a busca no vault com o cursor no campo.
fn open(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    workspace.open_view("search", window, cx);
    let view = workspace
        .view("search", window, cx)
        .and_then(|view| view.downcast::<SearchView>().ok());
    if let Some(view) = view {
        // Depois do desenho que põe o campo na tela.
        window.defer(cx, move |window, cx| {
            view.update(cx, |view, cx| view.focus_input(window, cx));
        });
    }
}

pub(crate) struct SearchView {
    workspace: WeakEntity<Workspace>,
    index: Entity<VaultIndex>,
    store: Entity<VaultStore>,
    input: Entity<InputState>,
    groups: Vec<Group>,
    /// A consulta dos resultados mostrados.
    searched: String,
    /// Notas com os trechos recolhidos.
    collapsed: BTreeSet<VaultPath>,
    /// O trecho aberto por último: (nota, trecho).
    selected: Option<(usize, usize)>,
    pending: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl SearchView {
    pub fn new(context: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("search.placeholder")));
        let subscriptions =
            [
                cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                    match event {
                        InputEvent::Change => this.schedule(cx),
                        InputEvent::PressEnter { .. } => {
                            this.run(cx);
                            this.open(0, 0, window, cx);
                        }
                        _ => {}
                    }
                }),
                cx.observe(&context.index, |this, _, cx| this.run(cx)),
                cx.observe(&context.store, |this, _, cx| this.run(cx)),
            ];
        Self {
            workspace: context.workspace.clone(),
            index: context.index.clone(),
            store: context.store.clone(),
            input,
            groups: Vec::new(),
            searched: String::new(),
            collapsed: BTreeSet::new(),
            selected: None,
            pending: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn focus_input(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Troca a consulta do campo e busca de novo.
    fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.set_value(query.to_owned(), window, cx);
            input.focus(window, cx);
        });
        self.run(cx);
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELAY).await;
            this.update(cx, |this, cx| this.run(cx)).ok();
        }));
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        let query = self.input.read(cx).value().to_string();
        if query != self.searched {
            self.collapsed.clear();
            self.selected = None;
        }
        let excluded = ExcludedFolders::new(&self.store.read(cx).config().excluded_folders);
        let data = self.index.read(cx).data();
        self.groups = data
            .search
            .search(&query, LIMIT, |path| !excluded.contains(path))
            .into_iter()
            .map(|hit| Group {
                lines: data.search.lines(&hit.path, &query),
                hit,
            })
            .collect();
        drop(data);
        self.searched = query;
        cx.notify();
    }

    fn toggle(&mut self, path: &VaultPath, cx: &mut Context<Self>) {
        if !self.collapsed.remove(path) {
            self.collapsed.insert(path.clone());
        }
        cx.notify();
    }

    /// Recolhe todos os grupos ou, se já estão recolhidos, abre todos.
    fn toggle_all(&mut self, cx: &mut Context<Self>) {
        if self.collapsed.len() < self.groups.len() {
            self.collapsed = self
                .groups
                .iter()
                .map(|group| group.hit.path.clone())
                .collect();
        } else {
            self.collapsed.clear();
        }
        cx.notify();
    }

    /// Abre o trecho `snippet` da nota `group` e destaca os termos nela.
    fn open(&mut self, group: usize, snippet: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = self.groups.get(group) else {
            return;
        };
        let (line, first) = match found.lines.get(snippet) {
            Some(hit) => (
                hit.line,
                hit.matches.first().and_then(|r| hit.snippet.get(r.clone())),
            ),
            None => (
                found.hit.line,
                found
                    .hit
                    .matches
                    .first()
                    .and_then(|r| found.hit.snippet.get(r.clone())),
            ),
        };
        let (path, first) = (found.hit.path.clone(), first.map(str::to_owned));
        self.selected = Some((group, snippet));
        let query = self.searched.clone();
        self.store.update(cx, |store, cx| {
            let mut session = store.session().clone();
            remember_search(&mut session.searches, &query);
            store.set_session(session, cx);
        });
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.open_line(&path, line, first.as_deref(), window, cx);
                workspace.mark_in_active(&query, cx);
            })
            .ok();
        cx.notify();
    }
}
