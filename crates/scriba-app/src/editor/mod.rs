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

mod blocks;
mod buffer;
mod find;
mod format;
mod input;
mod labels;
mod render;
mod resources;
mod surface;

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::text::editor_host::{Caret, CaretAffinity, LeafGeometry};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::*;
use scriba_core::preview::{self, DisplayText, Link, ListMarker, Unit, UnitKind};

use buffer::{Buffer, EditKind};
use find::FindBar;
pub use format::Format;
pub use labels::EditorLabels;
use resources::Resources;

actions!(
    scriba_editor,
    [
        Backspace,
        Delete,
        BackspaceWord,
        DeleteWord,
        Enter,
        LineBreak,
        Indent,
        Outdent,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        Home,
        End,
        SelectHome,
        SelectEnd,
        DocumentStart,
        DocumentEnd,
        SelectDocumentStart,
        SelectDocumentEnd,
        PageUp,
        PageDown,
        SelectPageUp,
        SelectPageDown,
        SelectAll,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
    ]
);

const KEY_CONTEXT: &str = "ScribaEditor";
/// Meio ciclo do cursor piscando.
const BLINK: Duration = Duration::from_millis(500);
/// Intervalo da rolagem enquanto se arrasta uma seleção para fora.
const DRAG_TICK: Duration = Duration::from_millis(16);
/// Faixa junto às bordas em que o arrasto já rola.
const DRAG_EDGE: Pixels = px(24.);

struct KeysBound;

impl Global for KeysBound {}

/// Registra os atalhos do editor uma vez por aplicação.
fn bind_keys(cx: &mut App) {
    if cx.has_global::<KeysBound>() {
        return;
    }
    cx.set_global(KeysBound);
    cx.bind_keys(find::key_bindings());
    macro_rules! keys {
        ($($key:literal => $action:ident),* $(,)?) => {
            cx.bind_keys([$(KeyBinding::new($key, $action, Some(KEY_CONTEXT))),*]);
        };
    }
    keys![
        "backspace" => Backspace,
        "shift-backspace" => Backspace,
        "delete" => Delete,
        "ctrl-backspace" => BackspaceWord,
        "ctrl-delete" => DeleteWord,
        "enter" => Enter,
        "shift-enter" => LineBreak,
        "tab" => Indent,
        "shift-tab" => Outdent,
        "left" => Left,
        "right" => Right,
        "up" => Up,
        "down" => Down,
        "shift-left" => SelectLeft,
        "shift-right" => SelectRight,
        "shift-up" => SelectUp,
        "shift-down" => SelectDown,
        "ctrl-left" => WordLeft,
        "ctrl-right" => WordRight,
        "ctrl-shift-left" => SelectWordLeft,
        "ctrl-shift-right" => SelectWordRight,
        "home" => Home,
        "end" => End,
        "shift-home" => SelectHome,
        "shift-end" => SelectEnd,
        "ctrl-home" => DocumentStart,
        "ctrl-end" => DocumentEnd,
        "ctrl-shift-home" => SelectDocumentStart,
        "ctrl-shift-end" => SelectDocumentEnd,
        "pageup" => PageUp,
        "pagedown" => PageDown,
        "shift-pageup" => SelectPageUp,
        "shift-pagedown" => SelectPageDown,
        "ctrl-a" => SelectAll,
        "ctrl-c" => Copy,
        "ctrl-insert" => Copy,
        "ctrl-x" => Cut,
        "shift-delete" => Cut,
        "ctrl-v" => Paste,
        "shift-insert" => Paste,
        "ctrl-z" => Undo,
        "ctrl-y" => Redo,
        "ctrl-shift-z" => Redo,
    ];
}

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
    /// Clique num link Markdown; o valor é a URL.
    LinkClicked(String),
    /// Clique num wikilink; o valor é o alvo escrito entre colchetes.
    WikiLinkClicked(String),
    /// Uma tarefa foi marcada ou desmarcada pelo checkbox. `offset` é a
    /// posição do caractere entre os colchetes. [`Self::Changed`] vem junto.
    TaskToggled { offset: usize, done: bool },
}

/// Texto de uma folha desenhada no último quadro.
struct LeafText {
    display: DisplayText,
    links: Vec<Link>,
    revealed: bool,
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

#[derive(Clone, Copy)]
struct Drag {
    /// Unidade que fica revelada até soltar o botão, para o texto não se mexer
    /// sob o ponteiro.
    revealed: Option<usize>,
    /// Onde o ponteiro está.
    position: Point<Pixels>,
}

struct Hit {
    offset: usize,
    unit: usize,
    affinity: CaretAffinity,
    link: Option<Link>,
    revealed: bool,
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
    labels: EditorLabels,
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
    find: Option<FindBar>,
    drag_scroll: Option<Task<()>>,
    caret_visible: bool,
    blink: Option<Task<()>>,
    /// Seleção e revisão para as quais o cursor está piscando.
    blink_for: (usize, usize, u64),
    frame: Frame,
    resources: Resources,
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
        // O cursor começa depois do frontmatter, para ele abrir como
        // propriedades e não como texto cru.
        if let [first, next, ..] = units.as_slice()
            && first.kind == UnitKind::Frontmatter
        {
            buffer.set_selection(next.range.start, next.range.start);
        }
        let unit_hashes = hash_units(buffer.text(), &units);
        let source = SharedString::from(buffer.text().to_owned());
        let list = ListState::new(units.len(), ListAlignment::Top, px(300.));
        Self {
            buffer,
            units,
            source,
            unit_hashes,
            revision: 0,
            mode: EditorMode::default(),
            appearance: EditorAppearance::default(),
            labels: EditorLabels::default(),
            today: SharedString::default(),
            focus_handle: cx.focus_handle(),
            list,
            affinity: CaretAffinity::Downstream,
            goal_x: None,
            pending: None,
            autoscroll: false,
            marked: None,
            drag: None,
            find: None,
            drag_scroll: None,
            caret_visible: true,
            blink: None,
            blink_for: (0, 0, 0),
            frame: Frame::default(),
            resources: Resources::default(),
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
        if text == self.buffer.text() {
            return;
        }
        let selection = self.buffer.selection();
        self.buffer = Buffer::new(text);
        self.buffer.set_selection(selection.anchor, selection.head);
        self.marked = None;
        self.drag = None;
        self.drag_scroll = None;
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
            self.list.remeasure();
            cx.notify();
        }
    }

    /// Intervalo selecionado, em bytes do texto.
    pub fn selection(&self) -> Range<usize> {
        self.buffer.selection().range()
    }

    /// Posição do cursor, em bytes do texto.
    pub fn cursor(&self) -> usize {
        self.buffer.selection().head
    }

    pub fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.buffer.set_selection(range.start, range.end);
        self.after_move(cx);
    }

    /// Põe o cursor em `offset` e rola até ele (outline, resultado de busca).
    pub fn scroll_to_offset(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.buffer.set_selection(offset, offset);
        let unit = preview::unit_at(&self.units, self.cursor());
        self.list.scroll_to(ListOffset {
            item_ix: unit,
            offset_in_item: px(0.),
        });
        self.after_move(cx);
    }

    /// Retângulo, em coordenadas da janela, onde fica o cursor na posição
    /// `offset`, se ela foi desenhada no último quadro. Serve para ancorar
    /// popups no texto.
    pub fn bounds_for_offset(&self, offset: usize) -> Option<Bounds<Pixels>> {
        if self.frame.revision != self.revision {
            return None;
        }
        let unit = preview::unit_at(&self.units, offset);
        // Numa tabela há uma folha por célula; as outras unidades têm uma só.
        let (key, text) = self
            .frame
            .texts
            .iter()
            .filter(|(key, _)| (**key >> 32) as usize == unit)
            .filter(|(_, text)| text.display.source_range().start <= offset)
            .max_by_key(|(_, text)| text.display.source_range().start)?;
        let geometry = self.frame.geometry.get(key)?;
        let position = geometry.position_for_index(text.display.to_display(offset));
        Some(Bounds::new(position, size(px(1.5), geometry.line_height())))
    }

    /// Se o cursor está na fase visível do piscar.
    pub fn caret_visible(&self) -> bool {
        self.caret_visible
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
                    cx.background_executor().timer(BLINK).await;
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

    pub fn appearance(&self) -> &EditorAppearance {
        &self.appearance
    }

    pub fn set_appearance(&mut self, appearance: EditorAppearance, cx: &mut Context<Self>) {
        if appearance != self.appearance {
            self.appearance = appearance;
            self.list.remeasure();
            cx.notify();
        }
    }

    /// Textos que o editor mostra, vindos das traduções do app.
    pub fn set_labels(&mut self, labels: EditorLabels, cx: &mut Context<Self>) {
        if labels != self.labels {
            self.labels = labels;
            self.list.remeasure();
            cx.notify();
        }
    }

    /// A data de hoje (`AAAA-MM-DD`). Sem ela, nenhum prazo aparece vencido.
    pub fn set_today(&mut self, today: impl Into<SharedString>, cx: &mut Context<Self>) {
        let today = today.into();
        if today != self.today {
            self.today = today;
            self.list.remeasure();
            cx.notify();
        }
    }

    /// Como achar o arquivo de uma imagem local: recebe o caminho escrito na
    /// nota (já sem `%20`) e devolve o caminho no disco. É chamado uma vez por
    /// alvo; o resultado fica guardado até [`Self::invalidate_resources`].
    /// Endereços remotos nunca são carregados.
    pub fn set_image_resolver(&mut self, resolver: impl Fn(&str) -> Option<PathBuf> + 'static) {
        self.resources.set_image_resolver(resolver);
        self.list.remeasure();
    }

    /// Como obter o Markdown de um `![[nota]]`: recebe o alvo escrito. Também
    /// é chamado uma vez por alvo.
    pub fn set_embed_resolver(&mut self, resolver: impl Fn(&str) -> Option<String> + 'static) {
        self.resources.set_embed_resolver(resolver);
        self.list.remeasure();
    }

    /// Esquece imagens e embeds já resolvidos, para quando os arquivos mudam
    /// (inclusive os que antes não existiam).
    pub fn invalidate_resources(&mut self, cx: &mut Context<Self>) {
        for path in self.resources.clear() {
            ImageSource::from(path).remove_asset(cx);
        }
        self.list.remeasure();
        cx.notify();
    }

    /// Refaz as unidades depois de o texto mudar.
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
        self.units = Rc::new(units);
        self.source = self.buffer.text().to_owned().into();
        self.unit_hashes = hashes;
        self.revision += 1;
        self.pending = None;
        self.goal_x = None;
        self.affinity = CaretAffinity::Downstream;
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
        }
        self.autoscroll = true;
        cx.notify();
    }

    fn after_move(&mut self, cx: &mut Context<Self>) {
        self.affinity = CaretAffinity::Downstream;
        self.goal_x = None;
        self.pending = None;
        self.autoscroll = true;
        cx.notify();
    }

    fn move_to(&mut self, head: usize, select: bool, cx: &mut Context<Self>) {
        let anchor = if select {
            self.buffer.selection().anchor
        } else {
            head
        };
        self.buffer.set_selection(anchor, head);
        self.after_move(cx);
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
        (self.focus_handle.is_focused(window) || self.find.is_some())
            .then(|| preview::unit_at(&self.units, self.cursor()))
    }

    fn is_revealed(&self, unit: usize, window: &Window) -> bool {
        match self.mode {
            EditorMode::Source => true,
            EditorMode::Reading => false,
            EditorMode::LivePreview => self.revealed_unit(window) == Some(unit),
        }
    }

    /// A geometria da unidade, se o último quadro a desenhou com o texto atual
    /// e revelada como está agora.
    fn leaf(&self, unit: usize, window: &Window) -> Option<(&LeafGeometry, &DisplayText)> {
        if self.frame.revision != self.revision {
            return None;
        }
        let key = leaf_key(unit, 0);
        let text = self.frame.texts.get(&key)?;
        if text.revealed != self.is_revealed(unit, window) {
            return None;
        }
        Some((self.frame.geometry.get(&key)?, &text.display))
    }

    /// Onde o cursor está no último quadro.
    fn caret_point(&self, window: &Window) -> Option<(Point<Pixels>, &LeafGeometry)> {
        let unit = preview::unit_at(&self.units, self.cursor());
        let (geometry, display) = self.leaf(unit, window)?;
        let position = geometry.position_for_caret(Caret {
            index: display.to_display(self.cursor()),
            affinity: self.affinity,
        });
        Some((position, geometry))
    }

    fn vertical(&mut self, down: bool, select: bool, window: &mut Window, cx: &mut Context<Self>) {
        let head = self.cursor();
        let unit = preview::unit_at(&self.units, head);
        let Some((position, geometry)) = self.caret_point(window) else {
            self.vertical_by_line(down, select, cx);
            return;
        };
        let x = self.goal_x.unwrap_or(position.x);
        let line = geometry.line_height();
        let y = if down {
            position.y + line * 1.5
        } else {
            position.y - line * 0.5
        };
        let bounds = geometry.bounds();
        if y > bounds.top() && y < bounds.bottom() {
            let caret = geometry.caret_for_position(point(x, y));
            let Some((_, display)) = self.leaf(unit, window) else {
                return;
            };
            let offset = display.to_source(caret.index);
            self.move_to(offset, select, cx);
            self.affinity = caret.affinity;
        } else {
            let next = if down {
                (unit + 1 < self.units.len()).then(|| unit + 1)
            } else {
                unit.checked_sub(1)
            };
            let text = self.buffer.text();
            match next {
                Some(next) => {
                    let body = self.units[next].body(text);
                    let offset = if down { body.start } else { body.end };
                    self.move_to(offset, select, cx);
                    self.pending = Some(Pending::Edge {
                        unit: next,
                        top: down,
                        x,
                        select,
                    });
                }
                None => {
                    let body = self.units[unit].body(text);
                    let offset = if down { body.end } else { body.start };
                    self.move_to(offset, select, cx);
                }
            }
        }
        self.goal_x = Some(x);
    }

    /// Movimento vertical sem geometria: uma linha de origem, mesma coluna.
    fn vertical_by_line(&mut self, down: bool, select: bool, cx: &mut Context<Self>) {
        let head = self.cursor();
        let text = self.buffer.text();
        let line = self.buffer.line_at(head);
        let column = text[line.start..head].chars().count();
        let target = if down {
            text[line.end..]
                .find('\n')
                .map(|at| self.buffer.line_at(line.end + at + 1))
        } else {
            line.start
                .checked_sub(1)
                .map(|previous| self.buffer.line_at(self.buffer.clip(previous)))
        };
        let offset = match target {
            Some(target) => text[target.clone()]
                .char_indices()
                .nth(column)
                .map_or(target.end, |(at, _)| target.start + at),
            None if down => text.len(),
            None => 0,
        };
        self.move_to(offset, select, cx);
    }

    /// Home/End na linha visual, que difere da linha de origem quando há quebra.
    fn line_edge(&mut self, end: bool, select: bool, window: &mut Window, cx: &mut Context<Self>) {
        let unit = preview::unit_at(&self.units, self.cursor());
        let hit = self.caret_point(window).map(|(position, geometry)| {
            let bounds = geometry.bounds();
            let far = px(100_000.);
            let x = if end {
                bounds.right() + far
            } else {
                bounds.left() - far
            };
            geometry.caret_for_position(point(x, position.y + geometry.line_height() / 2.))
        });
        let target = hit.and_then(|caret| {
            let (_, display) = self.leaf(unit, window)?;
            Some((display.to_source(caret.index), caret.affinity))
        });
        match target {
            Some((offset, affinity)) => {
                self.move_to(offset, select, cx);
                self.affinity = affinity;
            }
            None => {
                let line = self.buffer.line_at(self.cursor());
                let offset = if end { line.end } else { line.start };
                self.move_to(offset, select, cx);
            }
        }
    }

    fn page(&mut self, down: bool, select: bool, window: &mut Window, cx: &mut Context<Self>) {
        let viewport = self.list.viewport_bounds();
        let step = (viewport.size.height - px(48.)).max(px(24.));
        let (mut position, half_line) = match self.caret_point(window) {
            Some((position, geometry)) => (position, geometry.line_height() / 2.),
            None => (viewport.origin, px(12.)),
        };
        position.x = self.goal_x.unwrap_or(position.x);
        position.y = (position.y + half_line)
            .max(viewport.top() + half_line)
            .min(viewport.bottom() - half_line);
        self.list.scroll_by(if down { step } else { -step });
        self.goal_x = Some(position.x);
        self.pending = Some(Pending::Page {
            position,
            down,
            select,
        });
        cx.notify();
    }

    /// A posição do texto sob um ponto da janela.
    fn hit(&self, position: Point<Pixels>) -> Option<Hit> {
        let first = self.list.logical_scroll_top().item_ix;
        let mut found = None;
        for ix in first..self.units.len() {
            let Some(bounds) = self.list.bounds_for_item(ix) else {
                break;
            };
            found = Some((ix, bounds));
            if position.y < bounds.bottom() {
                break;
            }
        }
        let (unit, bounds) = found?;
        let text = self.buffer.text();
        let body = self.units[unit].body(text);
        let at_end = |offset| Hit {
            offset,
            unit,
            affinity: CaretAffinity::Downstream,
            link: None,
            revealed: false,
        };
        // Abaixo do último bloco: fim do documento.
        if unit + 1 == self.units.len() && position.y >= bounds.bottom() {
            return Some(at_end(text.len()));
        }

        let distance = |geometry: &LeafGeometry| {
            let b = geometry.bounds();
            let dy = (b.top() - position.y)
                .max(position.y - b.bottom())
                .max(px(0.));
            let dx = (b.left() - position.x)
                .max(position.x - b.right())
                .max(px(0.));
            (dy, dx)
        };
        let nearest = self
            .frame
            .geometry
            .iter()
            .filter(|(key, _)| (**key >> 32) as usize == unit)
            .filter(|_| self.frame.revision == self.revision)
            .min_by(|a, b| {
                distance(a.1)
                    .partial_cmp(&distance(b.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        let Some((key, geometry)) = nearest else {
            return Some(at_end(body.start));
        };
        let Some(leaf) = self.frame.texts.get(key) else {
            return Some(at_end(body.start));
        };
        let caret = geometry.caret_for_position(position);
        let line = geometry.line_height();
        let link = leaf.links.iter().find(|link| {
            let start = leaf.display.to_display(link.range.start);
            let end = leaf.display.to_display(link.range.end);
            let from = geometry.position_for_caret(Caret::new(start));
            let to = geometry.position_for_caret(Caret::upstream(end));
            if from.y == to.y {
                position.y >= from.y
                    && position.y < from.y + line
                    && position.x >= from.x
                    && position.x <= to.x
            } else {
                caret.index > start && caret.index < end
            }
        });
        Some(Hit {
            offset: leaf.display.to_source(caret.index),
            unit,
            affinity: caret.affinity,
            link: link.cloned(),
            revealed: leaf.revealed,
        })
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let revealed = self.revealed_unit(window);
        window.focus(&self.focus_handle, cx);
        let Some(hit) = self.hit(event.position) else {
            return;
        };
        let follows =
            self.mode == EditorMode::Reading || !hit.revealed || event.modifiers.secondary(cx);
        if let Some(link) = hit.link
            && follows
            && !event.modifiers.shift
        {
            cx.emit(if link.wiki {
                MarkdownEditorEvent::WikiLinkClicked(link.target)
            } else {
                MarkdownEditorEvent::LinkClicked(link.target)
            });
            return;
        }

        self.drag = Some(Drag {
            revealed: revealed.or(Some(hit.unit)),
            position: event.position,
        });
        let (anchor, head) = if event.modifiers.shift {
            (self.buffer.selection().anchor, hit.offset)
        } else {
            let range = match event.click_count {
                0 | 1 => hit.offset..hit.offset,
                2 => self.buffer.word_at(hit.offset),
                _ => self.buffer.line_at(hit.offset),
            };
            (range.start, range.end)
        };
        self.buffer.set_selection(anchor, head);
        self.affinity = hit.affinity;
        self.goal_x = None;
        self.pending = None;
        cx.notify();
    }

    /// Quanto rolar por passo com o ponteiro em `position`: nada longe das
    /// bordas, mais rápido quanto mais para fora.
    fn drag_speed(&self, position: Point<Pixels>) -> Pixels {
        let viewport = self.list.viewport_bounds();
        let above = position.y - (viewport.top() + DRAG_EDGE);
        let below = position.y - (viewport.bottom() - DRAG_EDGE);
        let past = if above < px(0.) {
            above
        } else if below > px(0.) {
            below
        } else {
            return px(0.);
        };
        (past * 0.5).max(px(-48.)).min(px(48.))
    }

    /// Leva a ponta da seleção até o texto sob o ponteiro, sem sair da tela.
    fn extend_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let viewport = self.list.viewport_bounds();
        let inside = point(
            position.x,
            position
                .y
                .max(viewport.top() + px(1.))
                .min(viewport.bottom() - px(1.)),
        );
        let Some(hit) = self.hit(inside) else {
            return;
        };
        let selection = self.buffer.selection();
        if hit.offset != selection.head {
            self.buffer.set_selection(selection.anchor, hit.offset);
            self.affinity = hit.affinity;
            cx.notify();
        }
    }

    fn mouse_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        drag.position = position;
        self.extend_drag(position, cx);
        if self.drag_speed(position) == px(0.) {
            self.drag_scroll = None;
            self.autoscroll = true;
        } else if self.drag_scroll.is_none() {
            self.autoscroll = false;
            self.drag_scroll = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(DRAG_TICK).await;
                    if this.update(cx, |this, cx| this.drag_step(cx)).is_err() {
                        break;
                    }
                }
            }));
        }
    }

    /// Um passo da rolagem com o botão preso fora da área.
    fn drag_step(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag else {
            return;
        };
        // Primeiro estende, com a geometria do quadro atual; depois rola.
        self.extend_drag(drag.position, cx);
        self.list.scroll_by(self.drag_speed(drag.position));
        cx.notify();
    }

    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        self.drag_scroll = None;
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    fn toggle_task(&mut self, unit: usize, cx: &mut Context<Self>) {
        if self.mode == EditorMode::Reading {
            return;
        }
        let Some(ListMarker::Task { done, state }) =
            self.units.get(unit).and_then(|unit| unit.marker.clone())
        else {
            return;
        };
        self.buffer
            .substitute(state.clone(), if done { " " } else { "x" });
        self.rebuild(cx);
        cx.emit(MarkdownEditorEvent::TaskToggled {
            offset: state.start,
            done: !done,
        });
        cx.emit(MarkdownEditorEvent::Changed);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection();
        if !range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buffer.text()[range].to_owned(),
            ));
        }
    }

    fn cut(&mut self, action: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection();
        if self.mode == EditorMode::Reading || range.is_empty() {
            return;
        }
        self.copy(&Copy, window, cx);
        let _ = action;
        self.edit(cx, |buffer| buffer.replace(range, "", EditKind::Other));
    }

    fn paste_clipboard(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.edit(cx, |buffer| buffer.paste(&text));
        }
    }

    /// O cursor está num bloco em que `-` e `>` não são marcadores.
    fn literal(&self) -> bool {
        let unit = preview::unit_at(&self.units, self.cursor());
        self.units.get(unit).is_some_and(|unit| {
            matches!(
                unit.kind,
                UnitKind::Code { .. }
                    | UnitKind::Frontmatter
                    | UnitKind::Table
                    | UnitKind::Raw
                    | UnitKind::Rule
            )
        })
    }

    fn line_break(buffer: &mut Buffer) {
        let eol = buffer.eol();
        buffer.insert(eol, EditKind::Typing);
    }

    fn enter(&mut self, _: &Enter, _: &mut Window, cx: &mut Context<Self>) {
        let literal = self.literal();
        self.edit(cx, |buffer| {
            if literal {
                Self::line_break(buffer);
            } else {
                blocks::enter(buffer);
            }
        });
    }

    fn backspace(&mut self, cx: &mut Context<Self>) {
        let literal = self.literal();
        self.edit(cx, |buffer| {
            if literal || !blocks::remove_marker(buffer) {
                buffer.backspace();
            }
        });
    }

    fn indent(&mut self, cx: &mut Context<Self>) {
        let literal = self.literal();
        self.edit(cx, |buffer| {
            if literal || !blocks::indent(buffer) {
                buffer.indent();
            }
        });
    }

    fn outdent(&mut self, cx: &mut Context<Self>) {
        let literal = self.literal();
        self.edit(cx, |buffer| {
            if literal || !blocks::outdent(buffer) {
                buffer.outdent();
            }
        });
    }
}

impl Render for MarkdownEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let family = if self.mode == EditorMode::Source {
            self.mono_family(cx)
        } else {
            self.text_family(cx)
        };
        let editor = cx.entity();
        let items = list(self.list.clone(), move |ix, window, cx| {
            editor.update(cx, |this, cx| this.render_item(ix, window, cx))
        })
        .size_full();

        macro_rules! moves {
            ($element:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
                $element$(.on_action(cx.listener(
                    |$this: &mut Self, _: &$action, $window: &mut Window, $cx: &mut Context<Self>| {
                        let _ = &$window;
                        $body
                    },
                )))*
            };
        }

        let element = div()
            .id("markdown-editor")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(family)
            .text_size(self.appearance.font_size)
            .line_height(relative(self.appearance.line_height))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste_clipboard))
            .on_action(cx.listener(Self::enter));
        let element = moves!(element,
            Backspace => |this, window, cx| this.backspace(cx),
            LineBreak => |this, window, cx| this.edit(cx, Self::line_break),
            Delete => |this, window, cx| this.edit(cx, |b| { b.delete(); }),
            BackspaceWord => |this, window, cx| this.edit(cx, |b| { b.backspace_word(); }),
            DeleteWord => |this, window, cx| this.edit(cx, |b| { b.delete_word(); }),
            Indent => |this, window, cx| this.indent(cx),
            Outdent => |this, window, cx| this.outdent(cx),
            Undo => |this, window, cx| this.edit(cx, |b| { b.undo(); }),
            Redo => |this, window, cx| this.edit(cx, |b| { b.redo(); }),
            Left => |this, window, cx| {
                let selection = this.selection();
                let to = if selection.is_empty() { this.buffer.prev(this.cursor()) } else { selection.start };
                this.move_to(to, false, cx)
            },
            Right => |this, window, cx| {
                let selection = this.selection();
                let to = if selection.is_empty() { this.buffer.next(this.cursor()) } else { selection.end };
                this.move_to(to, false, cx)
            },
            SelectLeft => |this, window, cx| { let to = this.buffer.prev(this.cursor()); this.move_to(to, true, cx) },
            SelectRight => |this, window, cx| { let to = this.buffer.next(this.cursor()); this.move_to(to, true, cx) },
            WordLeft => |this, window, cx| { let to = this.buffer.prev_word(this.cursor()); this.move_to(to, false, cx) },
            WordRight => |this, window, cx| { let to = this.buffer.next_word(this.cursor()); this.move_to(to, false, cx) },
            SelectWordLeft => |this, window, cx| { let to = this.buffer.prev_word(this.cursor()); this.move_to(to, true, cx) },
            SelectWordRight => |this, window, cx| { let to = this.buffer.next_word(this.cursor()); this.move_to(to, true, cx) },
            Up => |this, window, cx| this.vertical(false, false, window, cx),
            Down => |this, window, cx| this.vertical(true, false, window, cx),
            SelectUp => |this, window, cx| this.vertical(false, true, window, cx),
            SelectDown => |this, window, cx| this.vertical(true, true, window, cx),
            Home => |this, window, cx| this.line_edge(false, false, window, cx),
            End => |this, window, cx| this.line_edge(true, false, window, cx),
            SelectHome => |this, window, cx| this.line_edge(false, true, window, cx),
            SelectEnd => |this, window, cx| this.line_edge(true, true, window, cx),
            DocumentStart => |this, window, cx| this.move_to(0, false, cx),
            DocumentEnd => |this, window, cx| { let to = this.text().len(); this.move_to(to, false, cx) },
            SelectDocumentStart => |this, window, cx| this.move_to(0, true, cx),
            SelectDocumentEnd => |this, window, cx| { let to = this.text().len(); this.move_to(to, true, cx) },
            PageUp => |this, window, cx| this.page(false, false, window, cx),
            PageDown => |this, window, cx| this.page(true, false, window, cx),
            SelectPageUp => |this, window, cx| this.page(false, true, window, cx),
            SelectPageDown => |this, window, cx| this.page(true, true, window, cx),
            SelectAll => |this, window, cx| { let end = this.text().len(); this.buffer.set_selection(0, end); this.after_move(cx) },
        );

        let element = element
            .child(
                div()
                    .size_full()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .child(surface::Surface::new(cx.entity(), items.into_any_element())),
            )
            .vertical_scrollbar(&self.list);

        // A busca fica fora do contexto de edição, para as teclas dos campos
        // não mexerem na nota.
        div()
            .size_full()
            .relative()
            .key_context(find::FIND_CONTEXT)
            .on_action(
                cx.listener(|this, _: &find::OpenFind, window, cx| {
                    this.open_find(false, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &find::OpenReplace, window, cx| {
                this.open_find(true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &find::FindNext, _, cx| this.step_match(true, cx)))
            .on_action(
                cx.listener(|this, _: &find::FindPrevious, _, cx| this.step_match(false, cx)),
            )
            .on_action(cx.listener(|this, _: &find::CloseFind, window, cx| {
                if this.find.is_some() {
                    this.close_find(window, cx);
                } else {
                    // Sem busca aberta, o Escape segue para o app.
                    cx.propagate();
                }
            }))
            .child(element)
            .children(self.render_find(cx))
    }
}
