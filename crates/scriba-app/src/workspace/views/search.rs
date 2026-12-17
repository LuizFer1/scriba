//! Busca no texto de todas as notas. A sintaxe é a de [`scriba_core::search`]:
//! palavras (E), `"frases"`, `tag:#x` e `path:pasta`.

use crate::theme::metrics::TextCaption as _;
use std::ops::Range;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::search::SearchHit;
use scriba_core::vault::{ExcludedFolders, VaultPath};

use super::{PreviewAt, command_button, empty_state, header, hint, row, with_preview};
use crate::i18n::{t, tf};
use crate::workspace::Workspace;
use crate::workspace::index::{IndexData, VaultIndex};
use crate::workspace::panels::PanelContext;
use crate::workspace::store::VaultStore;

const LIMIT: usize = 100;
/// Espera sem digitar antes de buscar.
const DELAY: Duration = Duration::from_millis(120);

pub(crate) struct SearchView {
    workspace: WeakEntity<Workspace>,
    index: Entity<VaultIndex>,
    store: Entity<VaultStore>,
    input: Entity<InputState>,
    hits: Vec<SearchHit>,
    /// A consulta dos resultados mostrados.
    searched: String,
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
                            this.open(0, window, cx);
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
            hits: Vec::new(),
            searched: String::new(),
            pending: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn focus_input(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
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
        let excluded = ExcludedFolders::new(&self.store.read(cx).config().excluded_folders);
        let index = self.index.read(cx);
        self.hits = index
            .data()
            .search
            .search(&query, LIMIT, |path| !excluded.contains(path));
        self.searched = query;
        cx.notify();
    }

    fn open(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.hits.get(index).cloned() else {
            return;
        };
        // O primeiro achado da linha, para selecionar.
        let found = hit
            .matches
            .first()
            .and_then(|range| hit.snippet.get(range.clone()))
            .map(str::to_owned);
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.open_line(&hit.path, hit.line, found.as_deref(), window, cx)
            })
            .ok();
    }
}

/// O deslocamento do começo da linha (a partir de 1) no texto indexado.
fn line_offset(data: &IndexData, path: &VaultPath, line: usize) -> usize {
    let content = data.search.content(path).unwrap_or_default();
    content
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(str::len)
        .sum()
}

/// O trecho com os achados destacados.
fn highlighted(text: String, matches: &[Range<usize>], cx: &App) -> StyledText {
    let style = HighlightStyle {
        background_color: Some(cx.theme().primary.opacity(0.28)),
        color: Some(cx.theme().foreground),
        ..HighlightStyle::default()
    };
    let highlights: Vec<(Range<usize>, HighlightStyle)> = matches
        .iter()
        .filter(|range| text.get((*range).clone()).is_some())
        .map(|range| (range.clone(), style))
        .collect();
    StyledText::new(text).with_highlights(highlights)
}

impl Render for SearchView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let data = self.index.read(cx).shared();
        let rows: Vec<AnyElement> = self
            .hits
            .iter()
            .enumerate()
            .map(|(index, hit)| {
                // As reticências deslocam os destaques.
                let lead = if hit.clipped_start { "…" } else { "" };
                let tail = if hit.clipped_end { "…" } else { "" };
                let snippet = format!("{lead}{}{tail}", hit.snippet);
                let matches: Vec<Range<usize>> = hit
                    .matches
                    .iter()
                    .map(|m| m.start + lead.len()..m.end + lead.len())
                    .collect();
                let folder = hit.path.parent().map(|folder| folder.to_string());
                let offset = line_offset(&data.borrow(), &hit.path, hit.line);
                let row = row(("hit", index), cx);
                with_preview(
                    row,
                    self.workspace.clone(),
                    hit.path.clone(),
                    PreviewAt::Offset(offset),
                )
                .debug_selector(move || format!("hit-{index}"))
                .py_1()
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_semibold()
                                .child(highlighted(
                                    hit.path.stem().to_owned(),
                                    &hit.title_matches,
                                    cx,
                                )),
                        )
                        .children(folder.map(|folder| {
                            div()
                                .flex_none()
                                .text_caption()
                                .text_color(muted)
                                .child(SharedString::from(folder))
                        })),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(muted)
                        .line_clamp(2)
                        .child(highlighted(snippet, &matches, cx)),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.open(index, window, cx)))
                .into_any_element()
            })
            .collect();
        let count = (!self.searched.trim().is_empty())
            .then(|| tf("search.count", &[("count", &self.hits.len().to_string())]));
        div()
            .v_flex()
            .size_full()
            .child(header(t("view.search"), cx))
            .child(div().px_2().pb_1().child(Input::new(&self.input)))
            .child(
                div()
                    .id("search-results")
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_1()
                    .pb_3()
                    .when_some(count, |this, count| {
                        this.child(hint(count, cx).text_caption())
                    })
                    .when(self.searched.trim().is_empty(), |this| {
                        this.child(hint(t("search.help"), cx).text_caption())
                    })
                    .when(
                        !self.searched.trim().is_empty() && self.hits.is_empty(),
                        |this| {
                            this.child(
                                empty_state(
                                    IconName::Search,
                                    t("search.empty.title"),
                                    t("search.empty.text"),
                                    Some(command_button(
                                        "search-empty-open",
                                        "note.quick_open",
                                        "cmd.quick_open",
                                        &self.workspace,
                                        cx,
                                    )),
                                    cx,
                                )
                                .debug_selector(|| "search-empty".to_owned()),
                            )
                        },
                    )
                    .children(rows),
            )
    }
}
