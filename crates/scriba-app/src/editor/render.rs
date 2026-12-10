//! Desenho das unidades: cada uma é um item da lista, montado com os nós do
//! `editor_host` para que a geometria volte por chave.

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::base::text::TextViewStyle;
use gpui_kit::base::text::editor_host::{
    BlockNode, ColumnAlign, FlowPosition, ImageNode, InlineNode, LeafGeometry, Paragraph,
    RenderContext, Table, TextMark,
};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::preview::{
    self, ColumnAlign as ModelAlign, DisplayText, Image, Link, ListMarker, Role, Unit, UnitKind,
};
use scriba_core::tasks::FieldKey;
use scriba_core::time::frontmatter::{self, Property, Value};

use super::resources::Embed;
use super::{EditorMode, Frame, LeafText, MarkdownEditor, Pending, leaf_key};

/// Uma folha de texto de uma unidade.
pub(super) struct Part {
    /// 0 para o texto da unidade; células de tabela contam a partir de 1.
    pub part: usize,
    pub display: DisplayText,
}

/// O necessário para desenhar uma unidade de um documento (a nota ou um embed).
struct Row<'a> {
    source: &'a str,
    unit: &'a Unit,
    ix: usize,
    revealed: bool,
    /// Dentro de um embed não há chaves: nada é editável nem clicável.
    keyed: bool,
    /// Quantos embeds há em volta.
    depth: u8,
}

const HEADING_SCALE: [f32; 6] = [1.8, 1.5, 1.3, 1.15, 1.05, 1.0];
/// Quantas unidades de uma nota embutida são desenhadas.
const EMBED_LIMIT: usize = 100;
/// Até onde um embed pode conter outro.
const EMBED_DEPTH: u8 = 3;
/// Separa os identificadores dos elementos de cada embed.
const EMBED_IDS: usize = 1_000_003;
/// Folga lateral, em múltiplos do tamanho da fonte. Precisa caber um
/// marcador de título de nível 6 pendurado.
const GUTTER: f32 = 4.5;
/// Barra de citação mais o espaço depois dela.
const QUOTE_BAR: Pixels = px(15.);

/// A parte de `whole` dentro de um pedaço que começa em `start` com `len`
/// bytes, contada a partir do pedaço.
fn local_range(whole: &Range<usize>, start: usize, len: usize) -> Option<Range<usize>> {
    let range = whole.start.max(start)..whole.end.min(start + len);
    (!range.is_empty()).then(|| range.start - start..range.end - start)
}

fn heading_scale(level: u8) -> f32 {
    HEADING_SCALE[usize::from(level.clamp(1, 6) - 1)]
}

fn is_image_path(target: &str) -> bool {
    let target = target.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".bmp"]
        .iter()
        .any(|extension| target.ends_with(extension))
}

/// Desfaz o `%XX` que o Obsidian grava em caminhos com espaços.
fn percent_decode(target: &str) -> String {
    let bytes = target.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match hex {
            Some(byte) if bytes[at] == b'%' => {
                decoded.push(byte);
                at += 3;
            }
            _ => {
                decoded.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| target.to_owned())
}

/// As chaves do frontmatter, quando dá para mostrá-las como propriedades. Um
/// bloco vazio ou com linhas que não se entendem fica como texto.
fn properties(source: &str, unit: &Unit) -> Option<Vec<Property>> {
    if unit.kind != UnitKind::Frontmatter {
        return None;
    }
    frontmatter::properties(&source[unit.range.clone()]).filter(|found| !found.is_empty())
}

impl MarkdownEditor {
    /// As folhas de texto que a unidade desenha neste modo.
    pub(super) fn parts(&self, source: &str, unit: &Unit, revealed: bool) -> Vec<Part> {
        if !revealed {
            match unit.kind {
                UnitKind::Rule => return Vec::new(),
                UnitKind::Frontmatter if properties(source, unit).is_some() => return Vec::new(),
                UnitKind::Table => {
                    if let Some(table) = preview::table(source, unit) {
                        return table
                            .rows
                            .iter()
                            .flatten()
                            .enumerate()
                            .map(|(cell, block)| Part {
                                part: cell + 1,
                                display: DisplayText::build(source, block, false),
                            })
                            .collect();
                    }
                }
                _ if unit.is_media_only(source) => return Vec::new(),
                _ => {}
            }
        }
        vec![Part {
            part: 0,
            display: self.unit_display(source, unit, revealed).0,
        }]
    }

    /// O texto de uma unidade como é mostrado e os trechos que viraram
    /// etiqueta, cada um dizendo se é um prazo vencido.
    fn unit_display(
        &self,
        source: &str,
        unit: &Unit,
        revealed: bool,
    ) -> (DisplayText, Vec<(Range<usize>, bool)>) {
        let fields = if revealed || self.mode == EditorMode::Source {
            Vec::new()
        } else {
            preview::inline_fields(source, unit)
        };
        if fields.is_empty() {
            return (DisplayText::for_unit(source, unit, revealed), Vec::new());
        }
        let done = matches!(unit.marker, Some(ListMarker::Task { done: true, .. }));
        let labels: Vec<_> = fields
            .iter()
            .map(|field| {
                let label = self.labels.chip(field.key, &field.name, &field.value);
                (field.range.clone(), label)
            })
            .collect();
        let display = DisplayText::for_unit_with_chips(source, unit, &labels);
        let chips = fields
            .iter()
            .map(|field| {
                let overdue = field.key == FieldKey::Due
                    && !done
                    && preview::is_past(&field.value, &self.today);
                let range =
                    display.to_display(field.range.start)..display.to_display(field.range.end);
                (range, overdue)
            })
            .collect();
        (display, chips)
    }

    pub(super) fn text_family(&self, cx: &App) -> SharedString {
        self.appearance
            .font_family
            .clone()
            .unwrap_or_else(|| cx.theme().font_family.clone())
    }

    pub(super) fn mono_family(&self, cx: &App) -> SharedString {
        self.appearance
            .mono_font_family
            .clone()
            .unwrap_or_else(|| cx.theme().mono_font_family.clone())
    }

    fn resolve_image(&self, target: &str) -> Option<PathBuf> {
        if target.contains("://") {
            return None;
        }
        self.resources.image(&percent_decode(target))
    }

    /// Fundos da seleção, por folha.
    pub(super) fn decorations(
        &self,
        window: &Window,
        cx: &App,
    ) -> HashMap<u64, Vec<(Range<usize>, Hsla)>> {
        let selection = self.selection();
        let mut decorations: HashMap<u64, Vec<(Range<usize>, Hsla)>> = HashMap::new();
        self.highlight_matches(&mut decorations, window, cx);
        if selection.is_empty() {
            return decorations;
        }
        let color = cx.theme().selection;
        let source = self.text();
        let first = preview::unit_at(&self.units, selection.start);
        let last = preview::unit_at(&self.units, selection.end);
        for ix in first..=last {
            let unit = &self.units[ix];
            for part in self.parts(source, unit, self.is_revealed(ix, window)) {
                let range = part.display.to_display(selection.start)
                    ..part.display.to_display(selection.end);
                if !range.is_empty() {
                    decorations
                        .entry(leaf_key(ix, part.part))
                        .or_default()
                        .push((range, color));
                }
            }
        }
        decorations
    }

    /// Depois de a lista se posicionar: guarda a geometria, conclui movimentos
    /// pendentes, rola até o cursor e devolve o retângulo dele.
    pub(super) fn after_prepaint(
        &mut self,
        geometry: HashMap<u64, LeafGeometry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.frame = Frame {
            geometry,
            texts: std::mem::take(&mut self.frame.texts),
            revision: self.revision,
        };
        let mut redraw = self.resolve_pending(window);

        let unit = preview::unit_at(&self.units, self.cursor());
        let caret = self.caret_point(window).map(|(position, geometry)| {
            let line = geometry.line_height();
            let height = geometry.caret_height();
            Bounds::new(
                point(position.x, position.y + (line - height) / 2.),
                size(px(1.5), height),
            )
        });

        if self.autoscroll {
            let viewport = self.list.viewport_bounds();
            let outside = |target: Bounds<Pixels>| {
                if target.top() < viewport.top() {
                    target.top() - viewport.top()
                } else if target.bottom() > viewport.bottom() {
                    // Num bloco mais alto que a tela, vale o começo dele.
                    (target.bottom() - viewport.bottom()).min(target.top() - viewport.top())
                } else {
                    px(0.)
                }
            };
            match (caret, self.list.bounds_for_item(unit)) {
                (Some(caret), _) => {
                    let delta = outside(caret);
                    if delta != px(0.) {
                        self.list.scroll_by(delta);
                        redraw = true;
                    }
                    self.autoscroll = false;
                }
                // Longe, ainda sem medida: pula direto para o bloco. A lista
                // não rola por cima do que não mediu.
                (None, None) if viewport.size.height > px(0.) => {
                    self.list.scroll_to(ListOffset {
                        item_ix: unit,
                        offset_in_item: px(0.),
                    });
                    redraw = true;
                }
                // Medido mas não pintado: traz para a tela e tenta de novo.
                (None, Some(item)) if outside(item) != px(0.) => {
                    self.list.scroll_by(outside(item));
                    redraw = true;
                }
                (None, _) => self.autoscroll = false,
            }
        }

        if redraw {
            let editor = cx.entity();
            cx.defer(move |cx| editor.update(cx, |_, cx| cx.notify()));
        } else {
            window.invalidate_character_coordinates();
        }
        let editable = self.focus_handle.is_focused(window) && self.mode != EditorMode::Reading;
        self.sync_blink(editable && window.is_window_active(), cx);
        (editable && self.caret_visible).then_some(caret).flatten()
    }

    /// Devolve `true` se o cursor mudou e é preciso redesenhar.
    fn resolve_pending(&mut self, window: &Window) -> bool {
        let Some(pending) = self.pending.take() else {
            return false;
        };
        let (offset, affinity, select) = match pending {
            Pending::Edge {
                unit,
                top,
                x,
                select,
            } => {
                let Some((geometry, display)) = self.leaf(unit, window) else {
                    // Fora da tela: a rolagem automática traz o bloco e o
                    // movimento termina num próximo quadro. Um bloco à vista
                    // sem texto (régua, imagem) não tem o que resolver.
                    let viewport = self.list.viewport_bounds();
                    let visible = self.list.bounds_for_item(unit).is_some_and(|item| {
                        item.top() < viewport.bottom() && item.bottom() > viewport.top()
                    });
                    if !visible {
                        self.pending = Some(pending);
                    }
                    return false;
                };
                let bounds = geometry.bounds();
                let half = geometry.line_height() / 2.;
                let y = if top {
                    bounds.top() + half
                } else {
                    bounds.bottom() - half
                };
                let caret = geometry.caret_for_position(point(x, y));
                (display.to_source(caret.index), caret.affinity, select)
            }
            Pending::Page {
                position,
                down,
                select,
            } => {
                let Some(hit) = self.hit(position) else {
                    return false;
                };
                // A rolagem chegou ao fim: vai para a ponta do documento.
                if hit.offset == self.cursor() {
                    let end = if down { self.text().len() } else { 0 };
                    (end, hit.affinity, select)
                } else {
                    (hit.offset, hit.affinity, select)
                }
            }
        };
        let anchor = if select {
            self.buffer.selection().anchor
        } else {
            offset
        };
        self.buffer.set_selection(anchor, offset);
        self.affinity = affinity;
        self.autoscroll = true;
        true
    }

    pub(super) fn render_item(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let units = self.units.clone();
        let Some(unit) = units.get(ix) else {
            return Empty.into_any_element();
        };
        let source = self.source.clone();
        let row = Row {
            source: &source,
            unit,
            ix,
            revealed: self.is_revealed(ix, window),
            keyed: true,
            depth: 0,
        };
        let content = self.render_row(&row, window, cx);

        div()
            .w_full()
            .flex()
            .justify_center()
            .px(self.appearance.font_size * GUTTER)
            .when(ix == 0, |this| this.pt(px(24.)))
            .when(ix + 1 == units.len(), |this| this.pb(px(96.)))
            .child(
                div()
                    .w_full()
                    .when_some(self.appearance.max_line_width, |this, width| {
                        this.max_w(width)
                    })
                    .child(content),
            )
            .into_any_element()
    }

    /// Recuo, barras de citação e marcador de lista em volta do texto.
    fn render_row(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let unit = row.unit;
        let base = self.appearance.font_size;
        let column = base * 1.6;
        let line = base * self.appearance.line_height;
        let live_reveal = row.revealed && self.mode == EditorMode::LivePreview;
        // Revelada, a citação mostra o próprio `>` no lugar da barra.
        let border = if live_reveal {
            transparent_black()
        } else {
            cx.theme().border
        };
        let content = self.render_content(row, window, cx);

        let mut element = div().w_full().flex().items_stretch();
        if self.mode != EditorMode::Source {
            for _ in 0..unit.quote_depth {
                element = element.child(
                    div()
                        .flex_none()
                        .w(px(3.))
                        .mr(QUOTE_BAR - px(3.))
                        .bg(border),
                );
            }
        }
        // Revelada, a linha mostra o próprio recuo e marcador como texto.
        if !row.revealed && unit.list_depth > 0 {
            let marker = unit.marker.as_ref();
            let columns = unit.list_depth - u8::from(marker.is_some());
            if columns > 0 {
                element = element.child(div().flex_none().w(column * f32::from(columns)));
            }
            if let Some(marker) = marker {
                element = element.child(
                    div()
                        .flex_none()
                        .w(column)
                        .h(line)
                        .flex()
                        .items_center()
                        .child(self.render_marker(row, marker, cx)),
                );
            }
        }
        // Revelados, os marcadores crus ficam pendurados à esquerda, para o
        // texto não sair do lugar quando o cursor entra na linha.
        let hang = live_reveal.then(|| self.hang(row, window, cx)).flatten();
        element
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when_some(hang, |this, hang| this.ml(hang))
                    .child(content),
            )
            .into_any_element()
    }

    /// Quanto o texto de uma unidade revelada recua para a esquerda.
    fn hang(&self, row: &Row, window: &Window, cx: &App) -> Option<Pixels> {
        let unit = row.unit;
        let base = self.appearance.font_size;
        let (size, weight) = match unit.kind {
            UnitKind::Heading(level) => (base * heading_scale(level), FontWeight::SEMIBOLD),
            UnitKind::Paragraph | UnitKind::Raw | UnitKind::Blank => (base, FontWeight::NORMAL),
            _ => return None,
        };
        let prefix = &row.source[unit.range.start..][..unit.prefix_len(row.source)];
        if prefix.is_empty() && unit.list_depth == 0 {
            return None;
        }
        let run = TextRun {
            len: prefix.len(),
            font: Font {
                weight,
                ..font(self.text_family(cx))
            },
            color: cx.theme().foreground,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let width = window
            .text_system()
            .shape_line(prefix.to_owned().into(), size, &[run], None)
            .width;
        let hang = base * 1.6 * f32::from(unit.list_depth) - width;
        // O texto não passa da borda da janela.
        let room = base * GUTTER + QUOTE_BAR * f32::from(unit.quote_depth);
        Some(hang.max(-room))
    }

    fn render_marker(&self, row: &Row, marker: &ListMarker, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        match marker {
            ListMarker::Bullet => div()
                .pl(px(4.))
                .text_color(theme.muted_foreground)
                .child("•")
                .into_any_element(),
            ListMarker::Ordered(number) => div()
                .text_color(theme.muted_foreground)
                .child(number.clone())
                .into_any_element(),
            ListMarker::Task { done, .. } => {
                let ix = row.ix;
                let size = self.appearance.font_size * 1.05;
                let checkbox = div()
                    .id(("task", ix))
                    .size(size)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme.muted_foreground)
                    .when(*done, |this| {
                        this.bg(theme.primary).border_color(theme.primary).child(
                            Icon::new(IconName::Check)
                                .size(size * 0.8)
                                .text_color(theme.primary_foreground),
                        )
                    });
                if !row.keyed {
                    return checkbox.into_any_element();
                }
                checkbox
                    .debug_selector(move || format!("task-{ix}"))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_task(ix, cx);
                        }),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_content(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unit = row.unit;
        let base = self.appearance.font_size;
        let line = base * self.appearance.line_height;
        let source_mode = self.mode == EditorMode::Source;

        if !row.revealed {
            match unit.kind {
                UnitKind::Rule => {
                    return div()
                        .h(line)
                        .flex()
                        .items_center()
                        .child(div().h(px(1.)).w_full().bg(cx.theme().border))
                        .into_any_element();
                }
                UnitKind::Frontmatter => {
                    if let Some(found) = properties(row.source, unit) {
                        return self.render_properties(found, cx);
                    }
                }
                UnitKind::Table => {
                    if let Some(table) = self.render_table(row, window, cx) {
                        return table;
                    }
                }
                _ if unit.is_media_only(row.source) => {
                    return self.render_media(row, window, cx);
                }
                _ => {}
            }
        }

        let (display, chips) = self.unit_display(row.source, unit, row.revealed);
        let done = matches!(unit.marker, Some(ListMarker::Task { done: true, .. }));
        let text = self.render_text(
            row,
            0,
            display,
            &chips,
            unit.links.clone(),
            done && !row.revealed,
            window,
            cx,
        );

        let theme = cx.theme();
        let mut element = div().w_full().min_h(line);
        if source_mode {
            return element.child(text).into_any_element();
        }
        match &unit.kind {
            UnitKind::Heading(level) => {
                element = element
                    .text_size(base * heading_scale(*level))
                    .line_height(relative(1.35))
                    .font_weight(FontWeight::SEMIBOLD);
            }
            UnitKind::Code { .. } => {
                element = element
                    .font_family(self.mono_family(cx))
                    .text_size(base * 0.9)
                    .bg(theme.muted)
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(6.));
            }
            UnitKind::Frontmatter | UnitKind::Raw => {
                element = element
                    .font_family(self.mono_family(cx))
                    .text_size(base * 0.9)
                    .text_color(theme.muted_foreground);
            }
            UnitKind::Table => {
                element = element
                    .font_family(self.mono_family(cx))
                    .text_size(base * 0.9);
            }
            _ => {}
        }
        if done {
            element = element.text_color(theme.muted_foreground);
        }
        element.child(text).into_any_element()
    }

    fn render_context(&self, cx: &App) -> RenderContext {
        let theme = cx.theme();
        let style: TextViewStyle = RenderContext::from_app(cx)
            .style()
            .clone()
            .with_link(theme.link)
            .with_foreground(theme.foreground)
            .with_muted_foreground(theme.muted_foreground)
            .with_border(theme.border);
        RenderContext::from_app(cx)
            .with_style(style)
            .with_body_font_size(self.appearance.font_size)
    }

    /// Monta o parágrafo de uma folha e registra o texto para o hit-test.
    fn paragraph(
        &mut self,
        row: &Row,
        part: usize,
        display: &DisplayText,
        chips: &[(Range<usize>, bool)],
        struck: bool,
        cx: &App,
    ) -> (Paragraph, Vec<(Range<usize>, Hsla)>) {
        let theme = cx.theme();
        let code_unit = matches!(row.unit.kind, UnitKind::Code { .. });
        let source_mode = self.mode == EditorMode::Source;
        // Texto em composição aparece sublinhado.
        let marked = self
            .marked
            .as_ref()
            .filter(|_| row.keyed)
            .map(|range| display.to_display(range.start)..display.to_display(range.end));

        let mut paragraph = Paragraph::default();
        let mut colors = Vec::new();
        let mut text = String::new();
        let mut marks: Vec<(Range<usize>, TextMark)> = Vec::new();
        // Onde o trecho de texto aberto começa no texto exibido: as imagens
        // dividem a folha, e as marcas contam a partir de cada pedaço.
        let mut chunk = 0;
        let flush = |paragraph: &mut Paragraph,
                     text: &mut String,
                     marks: &mut Vec<(Range<usize>, TextMark)>,
                     chunk: usize| {
            if text.is_empty() {
                return;
            }
            if let Some(range) = marked
                .as_ref()
                .and_then(|marked| local_range(marked, chunk, text.len()))
            {
                marks.push((range, TextMark::default().underline()));
            }
            paragraph.push(InlineNode::new(std::mem::take(text)).marks(std::mem::take(marks)));
        };
        for run in &display.runs {
            if let Some(image) = run.image.and_then(|ix| row.unit.images.get(ix)) {
                flush(&mut paragraph, &mut text, &mut marks, chunk);
                let mut node = ImageNode::default();
                node.url = image.target.clone().into();
                node.alt = Some(image.alt.clone().into());
                paragraph.push(InlineNode::image(node));
                chunk = run.range.end;
                continue;
            }
            let start = text.len();
            text.push_str(&display.text[run.range.clone()]);
            let range = start..text.len();
            let style = run.style;
            let chip = chips.iter().find(|(chip, _)| *chip == run.range);
            let mark = TextMark {
                bold: style.bold,
                italic: style.italic,
                strikethrough: style.strikethrough || struck,
                // A etiqueta usa a pastilha do código.
                code: chip.is_some() || (style.code && !code_unit && !source_mode),
                underline: style.link && run.role == Role::Content,
                ..TextMark::default()
            };
            if mark != TextMark::default() {
                marks.push((range, mark));
            }
            if let Some((_, overdue)) = chip {
                let color = if *overdue {
                    theme.danger
                } else {
                    theme.muted_foreground
                };
                colors.push((run.range.clone(), color));
            } else if run.role == Role::Marker {
                colors.push((run.range.clone(), theme.muted_foreground));
            } else if style.link {
                colors.push((run.range.clone(), theme.link));
            }
        }
        flush(&mut paragraph, &mut text, &mut marks, chunk);
        if row.keyed {
            paragraph = paragraph.with_leaf_key(leaf_key(row.ix, part));
        }
        (paragraph, colors)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_text(
        &mut self,
        row: &Row,
        part: usize,
        display: DisplayText,
        chips: &[(Range<usize>, bool)],
        links: Vec<Link>,
        struck: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (paragraph, colors) = self.paragraph(row, part, &display, chips, struck, cx);
        let key = leaf_key(row.ix, part);
        let mut context = self.render_context(cx);
        if row.keyed {
            context = context.with_foreground_ranges(key, colors);
        }
        if !row.unit.images.is_empty() {
            let paths: HashMap<String, PathBuf> = row
                .unit
                .images
                .iter()
                // Uma nota embutida não é arquivo de imagem.
                .filter(|image| !image.embed || is_image_path(&image.target))
                .filter_map(|image| {
                    Some((image.target.clone(), self.resolve_image(&image.target)?))
                })
                .collect();
            let paths = Arc::new(paths);
            // Só arquivos locais: abrir uma nota não pode buscar nada na rede.
            context = context.with_image_source(move |url| {
                paths.get(url.as_ref()).cloned().unwrap_or_default().into()
            });
        }
        let node = BlockNode::Paragraph(paragraph);
        let flow = FlowPosition::at(&[&node], 0, true);
        let id: ElementId = if row.keyed {
            ("leaf", key).into()
        } else {
            ("embed-leaf", row.ix).into()
        };
        let element = node.render_with_id(id, flow, &context, window, cx);
        if row.keyed {
            self.frame.texts.insert(
                key,
                LeafText {
                    display,
                    links,
                    revealed: row.revealed,
                },
            );
        }
        element
    }

    fn render_table(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let table = preview::table(row.source, row.unit)?;
        let mut cell = 0;
        let mut rows = Vec::with_capacity(table.rows.len());
        let mut context = self.render_context(cx);
        let header_color = cx.theme().foreground;
        for (line, blocks) in table.rows.iter().enumerate() {
            let mut cells = Vec::with_capacity(blocks.len());
            for block in blocks {
                cell += 1;
                let display = DisplayText::build(row.source, block, false);
                let (paragraph, mut colors) = self.paragraph(row, cell, &display, &[], false, cx);
                cells.push(paragraph);
                // O cabeçalho do componente é apagado demais no tema escuro.
                if line == 0 && colors.is_empty() {
                    colors.push((0..display.text.len(), header_color));
                }
                if row.keyed {
                    let key = leaf_key(row.ix, cell);
                    context = context.with_foreground_ranges(key, colors);
                    self.frame.texts.insert(
                        key,
                        LeafText {
                            display,
                            links: block.links.clone(),
                            revealed: false,
                        },
                    );
                }
            }
            rows.push(cells);
        }
        let aligns = table
            .aligns
            .iter()
            .map(|align| match align {
                ModelAlign::None => ColumnAlign::None,
                ModelAlign::Left => ColumnAlign::Left,
                ModelAlign::Center => ColumnAlign::Center,
                ModelAlign::Right => ColumnAlign::Right,
            })
            .collect();
        let node = BlockNode::Table(Table::new(rows, aligns));
        let flow = FlowPosition::at(&[&node], 0, true);
        let id: ElementId = if row.keyed {
            ("table", row.ix).into()
        } else {
            ("embed-table", row.ix).into()
        };
        Some(node.render_with_id(id, flow, &context, window, cx))
    }

    /// Imagens e embeds que ocupam a unidade sozinhos.
    fn render_media(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut element = div().w_full().flex().flex_col().gap(px(8.)).py(px(4.));
        for (ix, image) in row.unit.images.iter().enumerate() {
            element = element.child(self.render_image(row, ix, image, window, cx));
        }
        element.into_any_element()
    }

    fn render_image(
        &mut self,
        row: &Row,
        image_ix: usize,
        image: &Image,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let source = &row.source[image.range.clone()];
        let missing = |cx: &App| {
            div()
                .text_color(cx.theme().muted_foreground)
                .child(SharedString::from(source.to_owned()))
                .into_any_element()
        };
        if image.embed && !is_image_path(&image.target) {
            if row.depth >= EMBED_DEPTH {
                return div()
                    .debug_selector(|| "embed-limit".to_owned())
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(IconName::Ellipsis))
                    .child(SharedString::from(source.to_owned()))
                    .into_any_element();
            }
            return match self.resources.embed(&image.target) {
                Some(embed) => {
                    // Identificadores próprios para os elementos de dentro.
                    let base = row
                        .ix
                        .wrapping_add(1)
                        .wrapping_mul(EMBED_IDS)
                        .wrapping_add(image_ix * EMBED_LIMIT);
                    self.render_embed(&embed, base, row.depth + 1, window, cx)
                }
                None => missing(cx),
            };
        }
        match self.resolve_image(&image.target) {
            Some(path) => {
                // `![[foto.png|300]]`: o texto alternativo é a largura.
                let width = image.embed.then(|| image.alt.parse::<f32>().ok()).flatten();
                img(path)
                    .max_w_full()
                    .rounded(px(6.))
                    .when_some(width, |this, width| this.w(px(width)))
                    .into_any_element()
            }
            None => missing(cx),
        }
    }

    /// O frontmatter como linhas de chave e valor; as listas viram etiquetas.
    fn render_properties(&self, found: Vec<Property>, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let base = self.appearance.font_size;
        let chips = |items: Vec<String>| {
            div()
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .children(items.into_iter().map(|item| {
                    div()
                        .px(px(6.))
                        .rounded(px(4.))
                        .bg(theme.muted)
                        .child(SharedString::from(item))
                }))
        };
        let rows = found.into_iter().map(|property| {
            let tags = matches!(property.key.as_str(), "tags" | "tag" | "aliases");
            let value = match property.value {
                Some(Value::List(items)) => chips(items).into_any_element(),
                Some(Value::Scalar(text)) if tags => chips(
                    text.split(',')
                        .map(|item| item.trim().to_owned())
                        .filter(|item| !item.is_empty())
                        .collect(),
                )
                .into_any_element(),
                Some(Value::Scalar(text)) => {
                    div().child(SharedString::from(text)).into_any_element()
                }
                // O que não se entende aparece como foi escrito.
                Some(Value::Unsupported) => div()
                    .font_family(self.mono_family(cx))
                    .children(
                        property
                            .raw
                            .lines()
                            .map(|line| div().child(SharedString::from(line.to_owned()))),
                    )
                    .into_any_element(),
                None => div().into_any_element(),
            };
            div()
                .flex()
                .items_start()
                .gap(px(12.))
                .child(
                    div()
                        .w(base * 8.)
                        .flex_none()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(property.key)),
                )
                .child(div().flex_1().min_w_0().child(value))
        });
        div()
            .debug_selector(|| "properties".to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(12.))
            .py(px(8.))
            .border_1()
            .border_color(theme.border)
            .rounded(px(6.))
            .text_size(base * 0.9)
            .child(div().flex().flex_col().gap(px(4.)).children(rows))
            .into_any_element()
    }

    fn render_embed(
        &mut self,
        embed: &Embed,
        base: usize,
        depth: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut element = div()
            .id(("embed", base))
            .debug_selector(move || format!("embed-{depth}"))
            .w_full()
            .border_l_2()
            .border_color(cx.theme().border)
            .pl(px(12.));
        // As propriedades são da nota, não do trecho incorporado.
        let shown = embed
            .units
            .iter()
            .filter(|unit| unit.kind != UnitKind::Frontmatter);
        for (ix, unit) in shown.take(EMBED_LIMIT).enumerate() {
            let row = Row {
                source: &embed.source,
                unit,
                ix: base.wrapping_add(ix),
                revealed: false,
                keyed: false,
                depth,
            };
            element = element.child(self.render_row(&row, window, cx));
        }
        element.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::local_range;

    #[test]
    fn marks_are_counted_from_each_text_chunk() {
        // "antes " + imagem (3 bytes) + " depois"
        assert_eq!(local_range(&(2..4), 0, 6), Some(2..4));
        assert_eq!(local_range(&(2..4), 9, 7), None);
        assert_eq!(local_range(&(10..12), 0, 6), None);
        assert_eq!(local_range(&(10..12), 9, 7), Some(1..3));
        assert_eq!(local_range(&(4..12), 0, 6), Some(4..6));
        assert_eq!(local_range(&(4..12), 9, 7), Some(0..3));
    }
}
