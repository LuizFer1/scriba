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
mod clipboard;
mod editing;
mod find;
mod format;
mod input;
mod labels;
mod mouse;
mod navigation;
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
use mouse::Drag;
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
