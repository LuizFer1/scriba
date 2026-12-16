//! Desenho das unidades: cada uma é um item da lista, montado com os nós do
//! `editor_host` para que a geometria volte por chave.

use std::collections::HashMap;
use std::ops::Range;

use gpui_kit::base::text::editor_host::LeafGeometry;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::preview::{self, Block, DisplayText, ListMarker, Unit, UnitKind};
use scriba_core::tasks::FieldKey;
use scriba_core::vault::VaultPath;

mod media;
mod properties;
mod table;
mod text;

use properties::properties;

use super::{EditorMode, Frame, MarkdownEditor, Pending, leaf_key};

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
const HEADING_SCALE: [f32; 6] = [1.8, 1.5, 1.3, 1.15, 1.05, 1.0];
/// Quantas unidades de uma nota embutida são desenhadas.
/// Folga lateral, em múltiplos do tamanho da fonte. Precisa caber um
/// marcador de título de nível 6 pendurado.
const GUTTER: f32 = 4.5;
/// Barra de citação mais o espaço depois dela.
const QUOTE_BAR: Pixels = px(15.);

fn heading_scale(level: u8) -> f32 {
    HEADING_SCALE[usize::from(level.clamp(1, 6) - 1)]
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
            let display = if self.reading() && !revealed {
                DisplayText::for_unit_reading(source, unit)
            } else {
                DisplayText::for_unit(source, unit, revealed)
            };
            return (display, Vec::new());
        }
        let done = matches!(unit.marker, Some(ListMarker::Task { done: true, .. }));
        let labels: Vec<_> = fields
            .iter()
            .map(|field| {
                let label = self.labels.chip(field.key, &field.name, &field.value);
                (field.range.clone(), label)
            })
            .collect();
        let display = DisplayText::for_unit_with_chips(source, unit, &labels, self.reading());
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
        let hidden = self.reading() && units.get(ix).is_some_and(|unit| unit.in_comment);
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
        // Comentário na Leitura: sem conteúdo, mas com as margens do começo e do fim.
        let content = if hidden {
            Empty.into_any_element()
        } else {
            self.render_row(&row, window, cx)
        };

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

    /// A dica do link sem destino, ancorada abaixo dele.
    pub(super) fn render_hint(&self) -> Option<impl IntoElement + use<>> {
        let (anchor, tooltip) = self.hint.clone()?;
        Some(deferred(
            anchored().position(anchor).snap_to_window().child(tooltip),
        ))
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
}
