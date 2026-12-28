//! A vista de um arquivo `.base`: a tabela da primeira visão, com células editáveis, e um
//! botão que alterna com o texto (o editor em Fonte).
//!
//! O texto vem da nota aberta, então a tabela mostra o que está no editor. As
//! linhas saem do índice na thread da interface; filtrar e ordenar roda no
//! segundo plano.

mod blocks;
mod cell_edit;
mod kind;
mod rows;
mod summary;
mod table;
pub use blocks::BaseBlocks;
pub use kind::EXTENSION;
use table::cell_text;

use scriba_shell::theme::metrics::TextCaption as _;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::table::{ColumnSort, DataTable, TableDelegate, TableEvent, TableState};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_features::bases::{
    BaseError, BaseErrorKind, SummaryKind, ViewResult, parse, run, sources,
};

use cell_edit::CellEdit;
use rows::RowCache;
use scriba_shell::i18n::{Locales, t, tf};
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::index::VaultIndex;
use scriba_shell::workspace::note_view::NoteView;
use scriba_shell::workspace::store::VaultStore;
use table::BaseTable;

pub const PLUGIN: Plugin = Plugin {
    id: "bases",
    profile: Profile::Full,
    locales: Locales {
        pt_br: include_str!("../locales/pt-BR.json"),
        en: include_str!("../locales/en.json"),
    },
    register: kind::register,
    about: Some(About {
        icon: IconName::Table2,
        group: Group::Notes,
        order: 7,
        brings: &[
            Brings {
                icon: IconName::Table2,
                key: "plugin.bases.files",
                command: None,
            },
            Brings {
                icon: IconName::Code,
                key: "plugin.bases.blocks",
                command: None,
            },
            Brings {
                icon: IconName::Terminal,
                key: "plugin.bases.new",
                command: Some("base.new"),
            },
        ],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};

/// A pausa na digitação antes de ler o texto de novo, como a busca do painel.
const TYPING_PAUSE: Duration = Duration::from_millis(300);

enum State {
    Indexing,
    /// O arquivo não pôde ser lido.
    Unreadable(String),
    /// Um filtro ou propriedade que o Scriba não executa.
    Failed(String),
    Table,
}

/// De onde vem o texto da base.
enum Source {
    /// A nota de um arquivo `.base` aberto.
    Note(Entity<NoteView>),
    /// O corpo de um bloco `base` dentro de uma nota.
    Text(String),
}

pub struct BaseView {
    source: Source,
    /// Falso no bloco de um embed: a tabela só mostra.
    interactive: bool,
    index: Entity<VaultIndex>,
    table: Entity<TableState<BaseTable>>,
    state: State,
    shows_text: bool,
    /// A visão escolhida; vale até a aba fechar.
    chosen: usize,
    /// Os nomes das visões do último texto lido.
    names: Vec<String>,
    /// A visão é cards ou lista, mostrada como tabela.
    drawn_as_table: bool,
    /// Revisão do índice (e se ele estava pronto) da última leitura.
    seen: (u64, bool),
    running: Option<Task<()>>,
    cache: RowCache,
    /// O texto da última leitura.
    parsed: String,
    typing: Option<Task<()>>,
    workspace: WeakEntity<Workspace>,
    store: Entity<VaultStore>,
    /// A célula em edição.
    edit: Option<CellEdit>,
    /// O foco chegou à tabela sem célula escolhida: a primeira será a ativa.
    select_first: bool,
    _cells: Subscription,
    _scrolled: Subscription,
    _index: Subscription,
    _note: Option<Subscription>,
}

pub(crate) fn describe(error: &BaseError) -> String {
    let message = match &error.kind {
        BaseErrorKind::Unsupported(text) => tf("base.error.unsupported", &[("text", text)]),
        BaseErrorKind::Syntax(text) => tf("base.error.syntax", &[("text", text)]),
        BaseErrorKind::Yaml(text) => tf("base.error.yaml", &[("text", text)]),
        BaseErrorKind::InvalidFilter => t("base.error.invalid_filter"),
        BaseErrorKind::NoView => t("base.error.no_view"),
        BaseErrorKind::NotAMap => t("base.error.not_a_map"),
    }
    .to_string();
    if error.line > 1 {
        let line = error.line.to_string();
        let args = [("line", line.as_str()), ("message", &message)];
        return tf("base.error_at", &args).to_string();
    }
    message
}

impl BaseView {
    pub fn new(
        note: Entity<NoteView>,
        index: Entity<VaultIndex>,
        workspace: WeakEntity<Workspace>,
        store: Entity<VaultStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(Source::Note(note), index, workspace, store, window, cx)
    }

    /// A tabela de `text`, sem aba de `.base`: o bloco `base` de uma nota.
    pub fn fixed(
        text: String,
        index: Entity<VaultIndex>,
        workspace: WeakEntity<Workspace>,
        store: Entity<VaultStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(Source::Text(text), index, workspace, store, window, cx)
    }

    fn build(
        source: Source,
        index: Entity<VaultIndex>,
        workspace: WeakEntity<Workspace>,
        store: Entity<VaultStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let table = cx.new(|cx| {
            TableState::new(BaseTable::default(), window, cx)
                .cell_selectable(true)
                .row_header(false)
        });
        let cells = cx.subscribe_in(&table, window, |this, _, event, window, cx| match event {
            TableEvent::DoubleClickedCell(row, col) => this.begin_edit(*row, *col, window, cx),
            TableEvent::ColumnWidthsChanged(_) => cx.notify(),
            _ => {}
        });
        let scrolled = cx.observe(&table, |_, _, cx| cx.notify());
        let subscription = cx.observe(&index, |this, index, cx| {
            let index = index.read(cx);
            let seen = (index.revision(), index.is_ready());
            if seen != this.seen {
                this.refresh(cx);
            }
        });
        let typed = match &source {
            Source::Note(note) => Some(cx.observe(note, |this, note, cx| {
                if note.read(cx).text(cx) != this.parsed {
                    this.wait_for_pause(cx);
                }
            })),
            Source::Text(_) => None,
        };
        let mut view = Self {
            source,
            interactive: true,
            index,
            table,
            state: State::Indexing,
            shows_text: false,
            chosen: 0,
            names: Vec::new(),
            drawn_as_table: false,
            seen: (0, false),
            running: None,
            cache: RowCache::default(),
            parsed: String::new(),
            typing: None,
            workspace,
            store,
            edit: None,
            select_first: false,
            _cells: cells,
            _scrolled: scrolled,
            _index: subscription,
            _note: typed,
        };
        view.refresh(cx);
        view
    }

    pub fn shows_text(&self) -> bool {
        self.shows_text
    }

    /// A nota aberta, cujo texto é o do arquivo; `None` no bloco de uma nota.
    pub fn note(&self) -> Option<&Entity<NoteView>> {
        match &self.source {
            Source::Note(note) => Some(note),
            Source::Text(_) => None,
        }
    }

    /// A edição de células só vale se `interactive`; ordenar, abas de visão e
    /// o menu de resumos seguem ativos.
    pub fn set_interactive(&mut self, interactive: bool) {
        self.interactive = interactive;
    }

    /// O texto da base: o do arquivo aberto ou o corpo do bloco.
    fn text(&self, cx: &App) -> String {
        match &self.source {
            Source::Note(note) => note.read(cx).text(cx),
            Source::Text(text) => text.clone(),
        }
    }

    /// Quantas linhas já foram refeitas. Para os testes.
    pub fn rows_rebuilt(&self) -> usize {
        self.cache.rebuilt()
    }

    /// Lê o texto de novo depois de uma pausa na digitação.
    fn wait_for_pause(&mut self, cx: &mut Context<Self>) {
        self.typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING_PAUSE).await;
            this.update(cx, |this, cx| this.refresh(cx)).ok();
        }));
    }

    /// Alterna entre a tabela e o texto; ao voltar à tabela, relê o texto.
    pub fn toggle_source(&mut self, cx: &mut Context<Self>) {
        if self.note().is_none() {
            return;
        }
        self.shows_text = !self.shows_text;
        if !self.shows_text {
            self.refresh(cx);
        }
        cx.notify();
    }

    /// Os nomes das visões da base.
    pub fn view_names(&self) -> &[String] {
        &self.names
    }

    /// O aviso de que a visão não é desenhada, se for o caso.
    pub fn notice(&self) -> Option<SharedString> {
        let shown = matches!(self.state, State::Table) && self.drawn_as_table;
        shown.then(|| t("base.drawn_as_table"))
    }

    /// Mostra a visão `index`.
    pub fn select_view(&mut self, index: usize, cx: &mut Context<Self>) {
        if index != self.chosen {
            self.table
                .update(cx, |table, _| table.delegate_mut().forget_sort());
        }
        self.chosen = index;
        self.refresh(cx);
    }

    /// A mensagem que ocupa o lugar da tabela, se houver.
    pub fn error(&self) -> Option<&str> {
        match &self.state {
            State::Unreadable(message) | State::Failed(message) => Some(message),
            State::Indexing | State::Table => None,
        }
    }

    /// Os rótulos das colunas mostradas.
    pub fn columns(&self, cx: &App) -> Vec<String> {
        self.table.read(cx).delegate().labels()
    }

    /// O texto das células mostradas, linha por linha.
    pub fn rows(&self, cx: &App) -> Vec<Vec<String>> {
        self.table.read(cx).delegate().texts()
    }

    /// O texto do resumo de cada coluna. Para os testes.
    pub fn summaries(&self, cx: &App) -> Vec<String> {
        self.table.read(cx).delegate().summary_texts().to_vec()
    }

    /// Escolhe o resumo da coluna `col`, como o menu do cabeçalho. Para os testes.
    pub fn choose_summary(
        &mut self,
        col: usize,
        kind: Option<SummaryKind>,
        cx: &mut Context<Self>,
    ) {
        self.table.update(cx, |table, cx| {
            table.delegate_mut().choose_summary(col, kind);
            cx.notify();
        });
        cx.notify();
    }

    /// Ordena a tabela pela coluna `col`, em ordem decrescente, como um clique
    /// no cabeçalho. Para os testes.
    pub fn sort_descending(&mut self, col: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let sort = ColumnSort::Descending;
            table.delegate_mut().perform_sort(col, sort, window, cx);
        });
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.running = None;
        self.typing = None;
        let index = self.index.read(cx);
        self.seen = (index.revision(), index.is_ready());
        if !index.is_ready() {
            self.state = State::Indexing;
            return cx.notify();
        }
        self.parsed = self.text(cx);
        let base = match parse(&self.parsed) {
            Ok(base) => base,
            Err(error) => return self.show_error(State::Unreadable(describe(&error)), cx),
        };
        self.names = base.views.iter().map(|view| view.name.clone()).collect();
        self.chosen = self.chosen.min(self.names.len().saturating_sub(1));
        let chosen = self.chosen;
        let rows = self.cache.rows(sources(&index.data()));
        let declared = base.views.get(chosen).map(|view| view.summaries.clone());
        self.table.update(cx, |table, _| {
            table
                .delegate_mut()
                .declare_summaries(declared.unwrap_or_default())
        });
        let revision = self.seen.0;
        self.running = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { run(&base, chosen, &rows) })
                .await;
            this.update(cx, |this, cx| this.finish(revision, result, cx))
                .ok();
        }));
    }

    /// Aplica o resultado da revisão `revision`; um resultado de revisão velha
    /// é descartado.
    pub fn finish(
        &mut self,
        revision: u64,
        result: Result<ViewResult, BaseError>,
        cx: &mut Context<Self>,
    ) {
        if revision != self.seen.0 {
            return;
        }
        match result {
            Ok(result) => {
                self.state = State::Table;
                self.drawn_as_table = result.drawn_as_table;
                self.table.update(cx, |table, cx| {
                    table.delegate_mut().set(result);
                    table.refresh(cx);
                });
                self.select_first_cell(cx);
                cx.notify();
            }
            Err(error) => self.show_error(State::Failed(describe(&error)), cx),
        }
    }

    fn show_error(&mut self, state: State, cx: &mut Context<Self>) {
        self.state = state;
        self.table.update(cx, |table, cx| {
            table.delegate_mut().clear();
            table.refresh(cx);
        });
        cx.notify();
    }

    fn toggle_button(&self, cx: &mut Context<Self>) -> Button {
        let key = if self.shows_text {
            "base.show_table"
        } else {
            "base.show_text"
        };
        Button::new("base-toggle")
            .ghost()
            .xsmall()
            .label(t(key))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_source(cx)))
    }

    fn view_tabs(&self, cx: &mut Context<Self>) -> Div {
        let tabs = self.names.iter().enumerate().map(|(index, name)| {
            let tab = Button::new(("base-view", index))
                .ghost()
                .xsmall()
                .selected(index == self.chosen)
                .label(name.clone())
                .on_click(cx.listener(move |this, _, _, cx| this.select_view(index, cx)));
            div()
                .debug_selector(move || format!("base-view-{index}"))
                .child(tab)
        });
        // Uma só visão não precisa de seletor.
        let shown = self.names.len() > 1;
        div()
            .h_flex()
            .gap_1()
            .when(shown, |this| this.children(tabs))
    }

    fn message(&self, text: SharedString, with_button: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let color = match self.state {
            State::Indexing => theme.muted_foreground,
            _ => theme.danger,
        };
        div()
            .v_flex()
            .items_center()
            .justify_center()
            .size_full()
            .gap_2()
            .text_color(color)
            .child(text)
            .when(with_button, |this| {
                let button = Button::new("base-error-source")
                    .label(t("base.show_text"))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_source(cx)));
                // `debug_selector` serve aos testes.
                this.child(
                    div()
                        .debug_selector(|| "base-error-source".to_owned())
                        .child(button),
                )
            })
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.state {
            State::Indexing => self.message(t("base.indexing"), false, cx),
            State::Unreadable(message) => {
                let text = tf("base.read_error", &[("message", message)]);
                self.message(text, self.note().is_some(), cx)
            }
            State::Failed(message) => {
                let text = tf("base.view_error", &[("message", message)]);
                self.message(text, false, cx)
            }
            State::Table => {
                let texts = self.table.read(cx).delegate().summary_texts();
                let any = texts.iter().any(|text| !text.is_empty());
                let footer = any.then(|| summary::footer(texts, &self.table, cx));
                return div()
                    .v_flex()
                    .size_full()
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .child(DataTable::new(&self.table).stripe(true)),
                    )
                    .children(footer)
                    .into_any_element();
            }
        }
        .into_any_element()
    }
}

impl Render for BaseView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.focus_new_edit(window, cx);
        let body = match &self.source {
            Source::Note(note) if self.shows_text => note.clone().into_any_element(),
            _ => self.body(cx),
        };
        let border = cx.theme().border;
        div()
            .v_flex()
            .size_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let selected = this.table.read(cx).selected_cell();
                let idle = this.edit.is_none() && !this.shows_text;
                if let ("enter", Some((row, col)), true) =
                    (event.keystroke.key.as_str(), selected, idle)
                {
                    this.begin_edit(row, col, window, cx);
                }
            }))
            .child(
                div()
                    .h_flex()
                    .flex_none()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(border)
                    .child(self.view_tabs(cx))
                    .children(self.note().map(|_| self.toggle_button(cx))),
            )
            .children(self.edit_bar(cx).filter(|_| !self.shows_text))
            .children(self.notice().map(|text| {
                let color = cx.theme().muted_foreground;
                div()
                    .flex_none()
                    .px_2()
                    .text_caption()
                    .text_color(color)
                    .child(text)
            }))
            .child(div().flex_1().min_h_0().child(body))
    }
}
