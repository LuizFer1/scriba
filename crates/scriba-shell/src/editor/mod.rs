//! Editor Markdown com live preview.
//!
//! O texto de origem é a única verdade ([`MarkdownEditor::text`] devolve
//! exatamente o que foi carregado e digitado). O documento é dividido em
//! unidades ([`scriba_core::preview::units`]); cada uma vira um item de uma
//! lista virtualizada e é desenhada pelo `editor_host` do `gpui-base`, que
//! devolve a geometria usada para cursor, clique e IME. Só a unidade sob o
//! cursor mostra os marcadores.
//!
//! O app cria a entidade, liga os resolvedores de imagem e embed e assina
//! [`MarkdownEditorEvent`]:
//!
//! ```ignore
//! let editor = cx.new(|cx| MarkdownEditor::new(text, cx));
//! cx.subscribe(&editor, |this, editor, event, cx| { /* … */ }).detach();
//! ```

mod anchor;
mod blocks;
mod buffer;
mod clipboard;
mod complete;
mod config;
mod editing;
mod find;
mod flash;
mod fold;
mod format;
mod found;
mod indent;
mod inline_fields;
mod input;
mod keys;
mod labels;
mod mouse;
mod navigation;
mod pairs;
mod paste;
mod properties;
mod render;
mod resources;
mod surface;
mod view;

use std::collections::{HashMap, hash_map::DefaultHasher};
use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::text::editor_host::{Caret, CaretAffinity, LeafGeometry};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, scroll::ScrollableElement as _};
use gpui_kit::*;
use scriba_core::frontmatter::PropertyType;
use scriba_core::preview::{self, DisplayText, Link, ListMarker, Unit, UnitKind};
use scriba_core::vault::VaultPath;

pub use anchor::Anchor;
use buffer::{Buffer, EditKind};
use complete::Completion;
pub use complete::CompletionItem;
use find::FindBar;
use fold::Folds;
pub use format::Format;
pub(crate) use inline_fields::registered_inline_fields;
pub use inline_fields::{Chip, ChipContext, InlineFields, register_inline_fields};
pub use keys::*;
pub use labels::EditorLabels;
use mouse::Drag;
pub use render::{CodeBlock, CodeRenderer, EmbedFile, EmbedRenderer};
pub use resources::EmbedSource;
use resources::Resources;

/// Modo do editor (D12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorMode {
    /// Formatado, com os marcadores visíveis só no bloco do cursor.
    #[default]
    LivePreview,
    /// Texto cru.
    Source,
    /// Formatado e somente leitura.
    Reading,
}

/// Como o bloco de Properties aparece (Decisão 8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PropertiesDisplay {
    #[default]
    Visible,
    /// Some no Live e na Leitura.
    Hidden,
    /// O YAML cru no Live.
    Source,
}

/// Opções de edição vindas das configurações. Só `properties` vale por
/// enquanto; as demais são lidas nas tarefas seguintes.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorOptions {
    pub line_numbers: bool,
    pub auto_pair: bool,
    /// `None` recua com Tab; `Some(n)` com `n` espaços.
    pub indent_spaces: Option<usize>,
    pub properties: PropertiesDisplay,
}

impl Default for EditorOptions {
    fn default() -> Self {
        Self {
            line_numbers: false,
            auto_pair: true,
            indent_spaces: None,
            properties: PropertiesDisplay::default(),
        }
    }
}

/// Aparência controlada pelas configurações do app (D21). Cores vêm do tema.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorAppearance {
    /// `None` usa a fonte do tema.
    pub font_family: Option<SharedString>,
    /// `None` usa a fonte monoespaçada do tema.
    pub mono_font_family: Option<SharedString>,
    pub font_size: Pixels,
    /// Múltiplo do tamanho da fonte.
    pub line_height: f32,
    /// `None` ocupa a largura toda.
    pub max_line_width: Option<Pixels>,
}

impl Default for EditorAppearance {
    fn default() -> Self {
        Self {
            font_family: None,
            mono_font_family: None,
            font_size: px(15.),
            line_height: 1.6,
            max_line_width: Some(px(760.)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownEditorEvent {
    /// O usuário mudou o texto.
    Changed,
    /// Colou uma imagem: a área de transferência não tinha texto.
    ImagePasted(Image),
    /// Clique num link Markdown; o valor é a URL.
    LinkClicked(String),
    /// Clique num wikilink; o valor é o alvo escrito entre colchetes.
    WikiLinkClicked(String),
    /// Uma tarefa foi marcada ou desmarcada pelo checkbox. `offset` é a
    /// posição do caractere entre os colchetes. [`Self::Changed`] vem junto.
    TaskToggled { offset: usize, done: bool },
    /// Um item da lista de `[[` com `key` foi aceito.
    CompletionAccepted { key: SharedString },
    /// O ponteiro entrou num link com destino, na Leitura ou com Ctrl. `origin`
    /// é a nota embutida onde o link está escrito; `anchor` são os limites dele.
    LinkHovered {
        target: String,
        wiki: bool,
        origin: Option<VaultPath>,
        anchor: Bounds<Pixels>,
    },
    /// O ponteiro saiu do link, ou algo o tornou obsoleto (rolar, clicar, editar).
    HoverEnded,
    /// As dobras de títulos mudaram; o valor são as linhas dobradas (a partir de 0).
    FoldsChanged(Vec<usize>),
    /// Pediu-se o tipo de uma propriedade (`None` volta a deduzi-lo do valor).
    PropertyTypeChanged {
        key: String,
        ty: Option<PropertyType>,
    },
}

/// Texto de uma folha desenhada no último quadro.
struct LeafText {
    display: DisplayText,
    links: Vec<Link>,
    /// A nota embutida onde a folha está escrita; `None` na nota aberta.
    origin: Option<VaultPath>,
    /// Intervalos, na origem, dos links desenhados sem destino.
    missing: Vec<Range<usize>>,
    revealed: bool,
    /// Cores do texto por trecho do texto exibido.
    colors: Vec<(Range<usize>, Hsla)>,
    /// Trechos do texto exibido desenhados com realce, e a cor dele.
    highlights: Vec<(Range<usize>, Hsla)>,
}

/// O que uma folha mostrou: texto, cores e realces, para os testes.
pub struct LeafStyle {
    pub text: String,
    pub colors: Vec<(Range<usize>, Hsla)>,
    pub highlights: Vec<(Range<usize>, Hsla)>,
}

/// O que o último quadro desenhou, para converter pixels em posições.
#[derive(Default)]
struct Frame {
    geometry: HashMap<u64, LeafGeometry>,
    texts: HashMap<u64, LeafText>,
    /// Revisão do texto desenhado.
    revision: u64,
}

/// Movimento que só pode ser resolvido depois de desenhar o destino.
enum Pending {
    /// Cursor entrou em outra unidade por cima ou por baixo, na coluna `x`.
    Edge {
        unit: usize,
        top: bool,
        x: Pixels,
        select: bool,
    },
    /// Page Up/Down: a posição na tela que o cursor ocupa depois de rolar.
    Page {
        position: Point<Pixels>,
        down: bool,
        select: bool,
    },
}

pub struct MarkdownEditor {
    buffer: Buffer,
    units: Rc<Vec<Unit>>,
    /// Cópia do texto que os itens da lista compartilham ao desenhar.
    source: SharedString,
    unit_hashes: Vec<u64>,
    revision: u64,
    mode: EditorMode,
    appearance: EditorAppearance,
    options: EditorOptions,
    /// Sobre um cartão, que tem a cor do fundo dos blocos de código.
    raised: bool,
    /// Só mostra o texto, todo, sem rolagem nem edição.
    still: bool,
    /// Num cartão ou painel: títulos e espaços menores que os de uma nota.
    compact: bool,
    /// Vista desenhada no topo da primeira unidade, rolando com a nota.
    header: Option<AnyView>,
    labels: EditorLabels,
    inline_fields: Option<InlineFields>,
    /// Data de hoje, `AAAA-MM-DD`, para destacar prazos vencidos.
    today: SharedString,
    focus_handle: FocusHandle,
    list: ListState,
    affinity: CaretAffinity,
    /// Coluna em pixels mantida entre movimentos verticais.
    goal_x: Option<Pixels>,
    pending: Option<Pending>,
    autoscroll: bool,
    /// Texto em composição pelo IME.
    marked: Option<Range<usize>>,
    drag: Option<Drag>,
    /// Canto de baixo do link sem destino sob o ponteiro, onde fica a dica.
    hint: Option<(Point<Pixels>, Entity<Tooltip>)>,
    /// O link com destino sob o ponteiro já anunciado por `LinkHovered`.
    link_hover: Option<(Range<usize>, Option<VaultPath>)>,
    /// Onde o ponteiro está sobre o editor, para reavaliar quando o Ctrl muda.
    pointer: Option<Point<Pixels>>,
    find: Option<FindBar>,
    /// Ocorrências de uma busca do vault aberta aqui; somem na próxima edição.
    found: Vec<Range<usize>>,
    folds: Folds,
    flash: Option<flash::Flash>,
    drag_scroll: Option<Task<()>>,
    caret_visible: bool,
    blink: Option<Task<()>>,
    /// Seleção e revisão para as quais o cursor está piscando.
    blink_for: (usize, usize, u64),
    frame: Frame,
    resources: Resources,
    completion: Completion,
    property_types: Option<properties::TypeProvider>,
    property_fields: properties::PropertyFields,
}

impl EventEmitter<MarkdownEditorEvent> for MarkdownEditor {}

impl Focusable for MarkdownEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn hash_units(source: &str, units: &[Unit]) -> Vec<u64> {
    units
        .iter()
        .map(|unit| {
            let mut hasher = DefaultHasher::new();
            source[unit.range.clone()].hash(&mut hasher);
            std::mem::discriminant(&unit.kind).hash(&mut hasher);
            (unit.quote_depth, unit.list_depth).hash(&mut hasher);
            // Um `[ref]: url` escrito em outro lugar muda o que este mostra.
            unit.links.len().hash(&mut hasher);
            hasher.finish()
        })
        .collect()
}

fn leaf_key(unit: usize, part: usize) -> u64 {
    ((unit as u64) << 32) | part as u64
}

impl MarkdownEditor {
    pub fn new(text: impl Into<String>, cx: &mut Context<Self>) -> Self {
        bind_keys(cx);
        let mut buffer = Buffer::new(text.into());
        let units = Rc::new(preview::units(buffer.text()));
        // O cursor começa depois do frontmatter e do `# Título` do começo,
        // para eles abrirem como propriedades e título, não como texto cru.
        let first = usize::from(
            units
                .first()
                .is_some_and(|unit| unit.kind == UnitKind::Frontmatter),
        );
        let start = render::leading_title(&units)
            .map_or(first, |title| title + 1)
            .min(units.len().saturating_sub(1));
        if start > 0 {
            let at = units[start].range.start;
            buffer.set_selection(at, at);
        }
        let unit_hashes = hash_units(buffer.text(), &units);
        let source = SharedString::from(buffer.text().to_owned());
        let list = ListState::new(units.len(), ListAlignment::Top, px(300.));
        // Callouts com `-` já nascem recolhidos.
        let mut folds = Folds::default();
        folds.refresh(&source, &units);
        Self {
            buffer,
            units,
            source,
            unit_hashes,
            revision: 0,
            mode: EditorMode::default(),
            appearance: EditorAppearance::default(),
            options: EditorOptions::default(),
            header: None,
            raised: false,
            still: false,
            compact: false,
            labels: EditorLabels::default(),
            inline_fields: None,
            today: SharedString::default(),
            focus_handle: cx.focus_handle(),
            list,
            affinity: CaretAffinity::Downstream,
            goal_x: None,
            pending: None,
            autoscroll: false,
            marked: None,
            drag: None,
            hint: None,
            link_hover: None,
            pointer: None,
            find: None,
            found: Vec::new(),
            folds,
            flash: None,
            drag_scroll: None,
            caret_visible: true,
            blink: None,
            blink_for: (0, 0, 0),
            frame: Frame::default(),
            resources: Resources::default(),
            completion: Completion::default(),
            property_types: None,
            property_fields: Default::default(),
        }
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    /// Recarrega o texto (mudança externa). Zera o histórico e não emite
    /// [`MarkdownEditorEvent::Changed`].
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let text = text.into();
        self.invalidate_resources(cx);
        self.folds.reset_callouts();
        if text == self.buffer.text() {
            self.refresh_folds();
            self.reveal_cursor();
            self.notify_folds(cx);
            cx.notify();
            return;
        }
        let selection = self.buffer.selection();
        self.buffer = Buffer::new(text);
        self.buffer.set_selection(selection.anchor, selection.head);
        self.marked = None;
        self.drag = None;
        self.drag_scroll = None;
        self.close_completion(cx);
        self.rebuild(cx);
    }

    pub fn mode(&self) -> EditorMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: EditorMode, cx: &mut Context<Self>) {
        if mode != self.mode {
            self.mode = mode;
            self.marked = None;
            self.pending = None;
            self.close_completion(cx);
            self.close_hint(cx);
            self.end_link_hover(cx);
            self.list.remeasure();
            cx.notify();
        }
    }

    /// Intervalo selecionado, em bytes do texto.
    pub fn selection(&self) -> Range<usize> {
        self.buffer.selection().range()
    }

    /// Conta as edições: muda sempre que o texto muda.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Posição do cursor, em bytes do texto.
    pub fn cursor(&self) -> usize {
        self.buffer.selection().head
    }

    /// A unidade em que o cursor está.
    pub fn cursor_unit(&self) -> usize {
        preview::unit_at(&self.units, self.cursor())
    }

    pub fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.buffer.set_selection(range.start, range.end);
        self.reveal(range.end);
        self.reveal(range.start);
        self.after_move(cx);
    }

    /// Põe o cursor em `offset` e rola até ele (outline, resultado de busca).
    pub fn scroll_to_offset(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.buffer.set_selection(offset, offset);
        self.reveal(offset);
        let unit = self.cursor_unit();
        self.list.scroll_to(ListOffset {
            item_ix: unit,
            offset_in_item: px(0.),
        });
        self.after_move(cx);
    }

    /// Pisca só quando há cursor para ver, e recomeça visível quando ele anda.
    fn sync_blink(&mut self, active: bool, cx: &mut Context<Self>) {
        let selection = self.buffer.selection();
        let state = (selection.anchor, selection.head, self.revision);
        if !active {
            self.blink = None;
            self.caret_visible = true;
        } else if self.blink.is_none() || state != self.blink_for {
            self.blink_for = state;
            self.caret_visible = true;
            self.blink = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(500))
                        .await;
                    let alive = this.update(cx, |this, cx| {
                        this.caret_visible = !this.caret_visible;
                        cx.notify();
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }));
        }
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let units = preview::units(self.buffer.text());
        let hashes = hash_units(self.buffer.text(), &units);
        let old = &self.unit_hashes;
        let prefix = old.iter().zip(&hashes).take_while(|(a, b)| a == b).count();
        let suffix = old
            .iter()
            .rev()
            .zip(hashes.iter().rev())
            .take(old.len().min(hashes.len()) - prefix)
            .take_while(|(a, b)| a == b)
            .count();
        let replaced = prefix..old.len() - suffix;
        let count = hashes.len() - suffix - prefix;
        if replaced.len() == count {
            // Mantém a rolagem dentro de um item alto que só mudou de conteúdo.
            if count > 0 {
                self.list.remeasure_items(replaced);
            }
        } else {
            self.list.splice(replaced, count);
        }
        self.folds
            .shift(&self.source, self.buffer.text(), &self.units);
        self.units = Rc::new(units);
        self.source = self.buffer.text().to_owned().into();
        self.unit_hashes = hashes;
        self.refresh_folds();
        self.reveal_cursor();
        self.notify_folds(cx);
        self.revision += 1;
        self.hint = None;
        self.end_link_hover(cx);
        self.pending = None;
        self.goal_x = None;
        self.affinity = CaretAffinity::Downstream;
        self.found.clear();
        self.refresh_matches(cx);
        cx.notify();
    }

    /// Liga ou desliga uma formatação na seleção ou nas linhas selecionadas,
    /// para a barra de ferramentas e os atalhos do app.
    pub fn format(&mut self, format: Format, cx: &mut Context<Self>) {
        self.edit(cx, |buffer| format::apply(buffer, format));
    }

    /// Insere um trecho que o desfazer não tira (o `id` de uma tarefa), em
    /// qualquer modo. Emite [`MarkdownEditorEvent::Changed`].
    pub fn insert_permanent(&mut self, at: usize, text: &str, cx: &mut Context<Self>) {
        self.buffer.insert_permanent(at, text);
        self.marked = None;
        self.rebuild(cx);
        cx.emit(MarkdownEditorEvent::Changed);
        cx.notify();
    }

    /// Passa uma edição do usuário pelo buffer, se o modo permitir.
    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Buffer)) {
        if self.mode == EditorMode::Reading {
            return;
        }
        let before = self.buffer.text().to_owned();
        change(&mut self.buffer);
        if self.buffer.text() != before {
            self.rebuild(cx);
            cx.emit(MarkdownEditorEvent::Changed);
            self.refresh_completion(cx);
        }
        self.autoscroll = true;
        cx.notify();
    }

    fn after_move(&mut self, cx: &mut Context<Self>) {
        self.close_completion(cx);
        self.affinity = CaretAffinity::Downstream;
        self.goal_x = None;
        self.pending = None;
        self.autoscroll = true;
        self.notify_folds(cx);
        cx.notify();
    }

    fn move_to(&mut self, head: usize, select: bool, cx: &mut Context<Self>) {
        let head = self.skip_hidden(head, head > self.cursor());
        let head = self.skip_marker(head);
        let anchor = if select {
            self.buffer.selection().anchor
        } else {
            head
        };
        self.buffer.set_selection(anchor, head);
        self.after_move(cx);
    }

    /// O cursor não para dentro de um marcador desenhado: vai para o começo do
    /// texto; um passo para trás a partir dali vai ao fim da linha de cima.
    fn skip_marker(&self, head: usize) -> usize {
        let text = self.buffer.text();
        let ix = preview::unit_at(&self.units, head);
        let Some(start) = self
            .units
            .get(ix)
            .and_then(|unit| self.kept_marker(unit, text))
        else {
            return head;
        };
        if head >= start {
            return head;
        }
        match ix.checked_sub(1) {
            Some(above) if self.cursor() == start && head + 1 == start => {
                self.units[above].body(text).end
            }
            _ => start,
        }
    }

    /// Unidade revelada, no live preview. Sem foco, nenhuma.
    fn revealed_unit(&self, window: &Window) -> Option<usize> {
        if self.mode != EditorMode::LivePreview {
            return None;
        }
        if let Some(drag) = self.drag {
            return drag.revealed;
        }
        // Na busca o foco está no campo, mas a ocorrência precisa aparecer.
        (self.focus_handle.is_focused(window) || self.find.is_some()).then(|| self.cursor_unit())
    }

    fn shows_properties_source(&self, unit: usize) -> bool {
        self.options.properties == PropertiesDisplay::Source
            && self
                .units
                .get(unit)
                .is_some_and(|u| u.kind == UnitKind::Frontmatter)
    }

    fn is_revealed(&self, unit: usize, window: &Window) -> bool {
        match self.mode {
            EditorMode::Source => true,
            EditorMode::Reading => false,
            EditorMode::LivePreview => {
                self.revealed_unit(window) == Some(unit) || self.shows_properties_source(unit)
            }
        }
    }
}
