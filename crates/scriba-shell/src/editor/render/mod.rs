//! Desenho das unidades: cada uma é um item da lista, montado com os nós do
//! `editor_host` para que a geometria volte por chave.

use std::collections::HashMap;
use std::ops::Range;

use gpui_kit::base::text::editor_host::LeafGeometry;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::preview::{self, Block, DisplayText, ListMarker, Unit, UnitKind};
use scriba_core::vault::VaultPath;

mod callout;
mod code_view;
mod controls;
mod gutter;
mod media;
mod row;
mod table;
mod text;
mod title;

pub(super) use title::leading_title;

use super::properties::properties;
use super::{ChipContext, EditorMode, Frame, MarkdownEditor, Pending, PropertiesDisplay, leaf_key};
use crate::theme::metrics::{CANVAS_TEXT, CARET_WIDTH, H2_TEXT, TITLE_TEXT};
pub use code_view::{CodeBlock, CodeRenderer};
pub use media::{EmbedFile, EmbedRenderer};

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
    /// A nota embutida de onde a linha vem; `None` na nota aberta.
    origin: Option<&'a VaultPath>,
}

impl Row<'_> {
    /// A folha de um embed que precisa de chave para ser colorida fica fora do
    /// hit-test: nenhuma unidade tem `key >> 32` com o bit alto ligado.
    fn leaf_key(&self, part: usize) -> u64 {
        let key = leaf_key(self.ix, part);
        if self.keyed { key } else { key | EMBED_LEAF }
    }
}

pub(super) const EMBED_LEAF: u64 = 1 << 63;
/// Títulos em relação ao texto; H1 e H2 são os 30 e 24 px do canvas sobre 17.
const HEADING_SCALE: [f32; 6] = [
    TITLE_TEXT / CANVAS_TEXT,
    H2_TEXT / CANVAS_TEXT,
    1.3,
    1.15,
    1.05,
    1.0,
];
/// O mesmo num cartão, onde o texto tem 14 px e o maior título, 16.
const COMPACT_HEADING_SCALE: [f32; 6] = [16. / 14., 15. / 14., 1., 1., 1., 1.];
/// A linha em branco de um cartão, em relação ao texto.
const COMPACT_GAP: f32 = 10. / 14.;
/// Quantas unidades de uma nota embutida são desenhadas.
/// Folga lateral, em múltiplos do tamanho da fonte. Precisa caber um
/// marcador de título de nível 6 pendurado.
const GUTTER: f32 = 4.5;

fn heading_scale(level: u8, compact: bool) -> f32 {
    let scale = if compact {
        COMPACT_HEADING_SCALE
    } else {
        HEADING_SCALE
    };
    scale[usize::from(level.clamp(1, 6) - 1)]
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
                                display: self.block_display(source, block),
                            })
                            .collect();
                    }
                }
                UnitKind::Code { .. } if self.code_renderer(unit, revealed).is_some() => {
                    return Vec::new();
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

    fn reading(&self) -> bool {
        self.mode == EditorMode::Reading
    }

    /// O texto de um bloco não revelado; na Leitura, sem os comentários.
    pub(super) fn block_display(&self, source: &str, block: &Block) -> DisplayText {
        if self.reading() {
            DisplayText::build_reading(source, block)
        } else {
            DisplayText::build(source, block, false)
        }
    }

    /// O texto de uma unidade como é mostrado e os trechos que viraram
    /// etiqueta, cada um dizendo se é um prazo vencido. Revelada, a linha de
    /// lista cujo marcador fica desenhado começa depois dele.
    fn unit_display(
        &self,
        source: &str,
        unit: &Unit,
        revealed: bool,
    ) -> (DisplayText, Vec<(Range<usize>, bool)>) {
        if let Some(from) = revealed.then(|| self.kept_marker(unit, source)).flatten() {
            let display = DisplayText::for_unit_revealed_from(source, unit, from);
            return (display, Vec::new());
        }
        let shown = self
            .inline_fields
            .filter(|_| !revealed && self.mode != EditorMode::Source);
        let fields = shown.map_or_else(Vec::new, |shown| {
            preview::inline_fields(source, unit, shown.names)
        });
        let Some(shown) = shown.filter(|_| !fields.is_empty()) else {
            let display = if self.reading() && !revealed {
                DisplayText::for_unit_reading(source, unit)
            } else {
                DisplayText::for_unit(source, unit, revealed)
            };
            return (display, Vec::new());
        };
        let context = ChipContext {
            done: matches!(unit.marker, Some(ListMarker::Task { done: true, .. })),
            today: &self.today,
        };
        let (labels, alerts): (Vec<_>, Vec<_>) = fields
            .iter()
            .map(|field| {
                let chip = (shown.chip)(field, &context);
                ((field.range.clone(), chip.text), chip.alert)
            })
            .unzip();
        let display = DisplayText::for_unit_with_chips(source, unit, &labels, self.reading());
        let chips = labels
            .iter()
            .zip(alerts)
            .map(|((field, _), alert)| {
                let range = display.to_display(field.start)..display.to_display(field.end);
                (range, alert)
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

    /// Numa linha sem texto (o item vazio), o caret tem a altura da fonte do
    /// corpo, como numa linha com texto; a geometria vazia só sabe a da linha.
    fn empty_caret_height(&self, unit: usize, window: &Window, cx: &App) -> Option<Pixels> {
        let (_, display) = self.leaf(unit, window)?;
        if !display.text.is_empty() {
            return None;
        }
        let text = window.text_system();
        let id = text.resolve_font(&font(self.text_family(cx)));
        let size = self.appearance.font_size;
        Some(text.ascent(id, size) + text.descent(id, size).abs())
    }

    pub(super) fn mono_family(&self, cx: &App) -> SharedString {
        self.appearance
            .mono_font_family
            .clone()
            .unwrap_or_else(|| cx.theme().mono_font_family.clone())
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
        self.highlight_flash(&mut decorations, window, cx);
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

        let unit = self.cursor_unit();
        let empty_line = self.empty_caret_height(unit, window, cx);
        let caret = self.caret_point(window).map(|(position, geometry)| {
            let line = geometry.line_height();
            let height = empty_line.unwrap_or_else(|| geometry.caret_height());
            Bounds::new(
                point(position.x, position.y + (line - height) / 2.),
                size(px(CARET_WIDTH), height),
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
                match self.page_from_live_view(&hit, position.y, down, window) {
                    Some((offset, affinity)) => (offset, affinity, select),
                    // A rolagem chegou ao fim: vai para a ponta do documento.
                    None if hit.offset == self.cursor() => {
                        let end = if down { self.text().len() } else { 0 };
                        (end, hit.affinity, select)
                    }
                    None => (hit.offset, hit.affinity, select),
                }
            }
        };
        let offset = self.skip_hidden(offset, offset > self.cursor());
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
        let in_comment = self.reading() && units.get(ix).is_some_and(|unit| unit.in_comment);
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
            origin: None,
        };
        // O `# Título` do começo sobe para o alto da nota, acima das propriedades.
        let title = self.leading_title();
        let lifted = self.lifted_title();
        // Comentário na Leitura, unidade dobrada ou título que subiu: sem
        // conteúdo, mas com as margens do começo e do fim.
        let content = if in_comment
            || self.is_hidden(ix)
            || self.properties_hidden(&row)
            || lifted == Some(ix)
        {
            Empty.into_any_element()
        } else if let Some(gap) = self.heading_gap(ix, row.revealed) {
            gap
        } else {
            self.render_row(&row, window, cx)
        };

        // Uma nota com `# Título` não mostra o nome do arquivo como título.
        let header = match (ix, title, lifted) {
            (0, _, Some(title)) => Some(self.render_leading_title(title, window, cx)),
            (0, None, _) => self.header.clone().map(AnyView::into_any_element),
            _ => None,
        };

        div()
            .w_full()
            .flex()
            .justify_center()
            .px(self.appearance.font_size * GUTTER)
            .when(ix == 0, |this| this.pt(px(36.)))
            .when(ix + 1 == units.len(), |this| this.pb(px(96.)))
            .child(
                div()
                    .w_full()
                    .when_some(self.appearance.max_line_width, |this, width| {
                        this.max_w(width)
                    })
                    .when(self.shows_line_numbers(), |this| {
                        this.pl(self.appearance.font_size * gutter::WIDTH)
                    })
                    .children(header)
                    .child(content),
            )
            .into_any_element()
    }

    /// A dica do link sem destino, ancorada abaixo dele.
    pub(super) fn render_hint(&self) -> Option<impl IntoElement + use<>> {
        let (anchor, tooltip) = self.hint.clone()?;
        Some(deferred(
            anchored().position(anchor).snap_to_window().child(tooltip),
        ))
    }

    /// O bloco de Properties some no Live e na Leitura quando as opções pedem.
    fn properties_hidden(&self, row: &Row) -> bool {
        self.options.properties == PropertiesDisplay::Hidden
            && !row.revealed
            && row.unit.kind == UnitKind::Frontmatter
            && properties(row.source, row.unit).is_some()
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
                UnitKind::Blank if self.compact && unit.marker.is_none() => {
                    return div().h(base * COMPACT_GAP).into_any_element();
                }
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
                        self.sync_property_fields(&found, window, cx);
                        return self.render_properties(found, window, cx);
                    }
                }
                UnitKind::Table => {
                    if let Some(table) = self.render_table(row, window, cx) {
                        return table;
                    }
                }
                UnitKind::Code { .. } if self.code_renderer(unit, false).is_some() => {
                    if let Some(renderer) = self.code_renderer(unit, false) {
                        return self.render_code_view(row, &renderer, window, cx);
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

        if let UnitKind::CalloutTitle(header) = &unit.kind
            && !row.revealed
            && !source_mode
        {
            let written = (!header.title.is_empty()).then_some(text);
            return self.render_callout_title(row, header.kind, written, cx);
        }

        let theme = cx.theme();
        let mut element = div().w_full().min_h(line);
        if source_mode {
            return element.child(text).into_any_element();
        }
        match &unit.kind {
            UnitKind::Heading(level) => {
                // O título da nota é mais justo, como no canvas.
                let leading = if self.lifted_title() == Some(row.ix) {
                    1.3
                } else {
                    1.35
                };
                element = element
                    .text_size(base * heading_scale(*level, self.compact))
                    .line_height(relative(leading))
                    .text_color(crate::theme::heading(cx))
                    .font_weight(FontWeight::SEMIBOLD);
            }
            UnitKind::Code { .. } => {
                element = element
                    .font_family(self.mono_family(cx))
                    .text_size(base * 0.9)
                    .bg(if self.compact {
                        theme.background
                    } else if self.raised {
                        theme.accent
                    } else {
                        theme.muted
                    })
                    .when(self.compact, |this| {
                        this.border_1().border_color(theme.border)
                    })
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(6.))
                    .relative()
                    .group(controls::CODE_GROUP);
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
        let copy = self.render_code_copy(row, cx);
        let element = element.child(text).children(copy).into_any_element();
        self.with_live_view(row, element, window, cx)
    }
}
