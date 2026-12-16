//! A vista de um arquivo `.base`: a tabela da primeira visão, só leitura, e um
//! botão que alterna com o texto (o editor em Fonte).
//!
//! O texto vem da nota aberta, então a tabela mostra o que está no editor. As
//! linhas saem do índice na thread da interface; filtrar e ordenar roda no
//! segundo plano.

mod rows;
mod table;

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::table::{ColumnSort, DataTable, TableDelegate, TableState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::bases::{BaseError, ViewResult, parse, run};

use crate::i18n::{t, tf};
use crate::workspace::index::VaultIndex;
use crate::workspace::note_view::NoteView;
use rows::RowCache;
use table::BaseTable;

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

pub struct BaseView {
    note: Entity<NoteView>,
    index: Entity<VaultIndex>,
    table: Entity<TableState<BaseTable>>,
    state: State,
    shows_text: bool,
    /// Revisão do índice (e se ele estava pronto) da última leitura.
    seen: (u64, bool),
    running: Option<Task<()>>,
    cache: RowCache,
    /// O texto da última leitura.
    parsed: String,
    typing: Option<Task<()>>,
    _index: Subscription,
    _note: Subscription,
}

fn describe(error: &BaseError) -> String {
    if error.line > 1 {
        let line = error.line.to_string();
        let args = [("line", line.as_str()), ("message", &error.message)];
        return tf("base.error_at", &args).to_string();
    }
    error.message.clone()
}

impl BaseView {
    pub fn new(
        note: Entity<NoteView>,
        index: Entity<VaultIndex>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let table = cx.new(|cx| TableState::new(BaseTable::default(), window, cx));
        let subscription = cx.observe(&index, |this, index, cx| {
            let index = index.read(cx);
            let seen = (index.revision(), index.is_ready());
            if seen != this.seen {
                this.refresh(cx);
            }
        });
        let typed = cx.observe(&note, |this, note, cx| {
            if note.read(cx).text(cx) != this.parsed {
                this.wait_for_pause(cx);
            }
        });
        let mut view = Self {
            note,
            index,
            table,
            state: State::Indexing,
            shows_text: false,
            seen: (0, false),
            running: None,
            cache: RowCache::default(),
            parsed: String::new(),
            typing: None,
            _index: subscription,
            _note: typed,
        };
        view.refresh(cx);
        view
    }

    pub fn shows_text(&self) -> bool {
        self.shows_text
    }

    /// A nota aberta, cujo texto é o do arquivo. Para os testes.
    pub fn note(&self) -> &Entity<NoteView> {
        &self.note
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
        self.shows_text = !self.shows_text;
        if !self.shows_text {
            self.refresh(cx);
        }
        cx.notify();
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
        self.parsed = self.note.read(cx).text(cx);
        let base = match parse(&self.parsed) {
            Ok(base) => base,
            Err(error) => return self.show_error(State::Unreadable(describe(&error)), cx),
        };
        let rows = self.cache.rows(index.data().base_sources());
        let revision = self.seen.0;
        self.running = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { run(&base, 0, &rows) })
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
                self.table.update(cx, |table, cx| {
                    table.delegate_mut().set(result);
                    table.refresh(cx);
                });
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
                self.message(text, true, cx)
            }
            State::Failed(message) => {
                let text = tf("base.view_error", &[("message", message)]);
                self.message(text, false, cx)
            }
            State::Table => return DataTable::new(&self.table).stripe(true).into_any_element(),
        }
        .into_any_element()
    }
}

impl Render for BaseView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.shows_text {
            self.note.clone().into_any_element()
        } else {
            self.body(cx)
        };
        let border = cx.theme().border;
        div()
            .v_flex()
            .size_full()
            .child(
                div()
                    .h_flex()
                    .flex_none()
                    .justify_end()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(border)
                    .child(self.toggle_button(cx)),
            )
            .child(div().flex_1().min_h_0().child(body))
    }
}
