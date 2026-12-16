//! Mouse: clique, arrasto com rolagem automática e seleção por pontos.

use super::*;

/// Intervalo da rolagem enquanto se arrasta uma seleção para fora.
const DRAG_TICK: Duration = Duration::from_millis(16);
/// Faixa junto às bordas em que o arrasto já rola.
const DRAG_EDGE: Pixels = px(24.);

#[derive(Clone, Copy)]
pub(super) struct Drag {
    /// Unidade que fica revelada até soltar o botão, para o texto não se mexer
    /// sob o ponteiro.
    pub(super) revealed: Option<usize>,
    /// Onde o ponteiro está.
    pub(super) position: Point<Pixels>,
}

pub(super) struct Hit {
    pub(super) offset: usize,
    pub(super) unit: usize,
    pub(super) affinity: CaretAffinity,
    pub(super) link: Option<Link>,
    /// A nota embutida onde o link está escrito.
    pub(super) origin: Option<VaultPath>,
    pub(super) revealed: bool,
    /// Se o link sob o ponteiro foi desenhado sem destino.
    pub(super) missing: bool,
}

impl MarkdownEditor {
    /// A posição do texto sob um ponto da janela.
    pub(super) fn hit(&self, position: Point<Pixels>) -> Option<Hit> {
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
            origin: None,
            revealed: false,
            missing: false,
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
            origin: leaf.origin.clone(),
            revealed: leaf.revealed,
            // Dentro de um embed os offsets são da nota embutida, não da hospedeira.
            missing: *key >> 63 == 0
                && link.is_some_and(|link| {
                    leaf.missing
                        .iter()
                        .any(|range| range.contains(&link.range.start))
                }),
        })
    }

    pub(super) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_hint(cx);
        self.end_link_hover(cx);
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
        self.close_completion(cx);
        cx.notify();
    }

    /// Quanto rolar por passo com o ponteiro em `position`: nada longe das
    /// bordas, mais rápido quanto mais para fora.
    pub(super) fn drag_speed(&self, position: Point<Pixels>) -> Pixels {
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
    pub(super) fn extend_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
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
            self.close_completion(cx);
            cx.notify();
        }
    }

    pub(super) fn mouse_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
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
    pub(super) fn drag_step(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag else {
            return;
        };
        // Primeiro estende, com a geometria do quadro atual; depois rola.
        self.extend_drag(drag.position, cx);
        self.list.scroll_by(self.drag_speed(drag.position));
        cx.notify();
    }

    /// Mostra a dica do link sem destino e anuncia o link com destino sob o
    /// ponteiro; `secondary` é o Ctrl (Cmd no Mac) pressionado.
    pub(super) fn mouse_hover(
        &mut self,
        position: Point<Pixels>,
        secondary: bool,
        cx: &mut Context<Self>,
    ) {
        self.pointer = Some(position);
        let hit = self.hit(position);
        let anchor = hit.as_ref().and_then(|hit| {
            if !hit.missing {
                return None;
            }
            Some(
                self.bounds_for_offset(hit.link.as_ref()?.range.start)?
                    .bottom_left(),
            )
        });
        if anchor != self.hint.as_ref().map(|(at, _)| *at) {
            self.hint = anchor.map(|at| {
                let text = self.labels.missing_link.clone();
                (at, cx.new(|_| Tooltip::new(text)))
            });
            cx.notify();
        }
        self.hover_link(hit, secondary, cx);
    }

    /// Emite `LinkHovered` ao entrar num link interno com destino, uma vez por link.
    fn hover_link(&mut self, hit: Option<Hit>, secondary: bool, cx: &mut Context<Self>) {
        let follows = self.mode == EditorMode::Reading || secondary;
        let hovered = hit
            .filter(|hit| follows && !hit.missing)
            .and_then(|hit| Some((hit.link?, hit.origin)))
            .filter(|(link, _)| {
                link.wiki
                    || !link
                        .target
                        .split('/')
                        .next()
                        .is_some_and(|s| s.contains(':'))
            });
        let key = hovered
            .as_ref()
            .map(|(link, origin)| (link.range.clone(), origin.clone()));
        if key == self.link_hover {
            return;
        }
        self.end_link_hover(cx);
        let Some((link, origin)) = hovered else {
            return;
        };
        let (Some(start), Some(end)) = (
            self.bounds_for_offset(link.range.start),
            self.bounds_for_offset(link.range.end),
        ) else {
            return;
        };
        self.link_hover = key;
        cx.emit(MarkdownEditorEvent::LinkHovered {
            target: link.target,
            wiki: link.wiki,
            origin,
            anchor: start.union(&end),
        });
    }

    /// Emite `HoverEnded` se havia um link anunciado.
    pub(super) fn end_link_hover(&mut self, cx: &mut Context<Self>) {
        if self.link_hover.take().is_some() {
            cx.emit(MarkdownEditorEvent::HoverEnded);
        }
    }

    /// O ponteiro saiu do editor.
    pub(super) fn pointer_left(&mut self, cx: &mut Context<Self>) {
        self.pointer = None;
        self.close_hint(cx);
        self.end_link_hover(cx);
    }

    /// O Ctrl mudou: reavalia o link sob o ponteiro parado.
    pub(super) fn modifiers_changed(&mut self, secondary: bool, cx: &mut Context<Self>) {
        if let Some(position) = self.pointer {
            self.mouse_hover(position, secondary, cx);
        }
    }

    /// Se a dica do link sem destino está à mostra.
    pub fn link_hint_visible(&self) -> bool {
        self.hint.is_some()
    }

    /// Fecha a dica; false se não havia nenhuma.
    pub(super) fn close_hint(&mut self, cx: &mut Context<Self>) -> bool {
        let shown = self.hint.take().is_some();
        if shown {
            cx.notify();
        }
        shown
    }

    pub(super) fn mouse_up(&mut self, cx: &mut Context<Self>) {
        self.drag_scroll = None;
        if self.drag.take().is_some() {
            cx.notify();
        }
    }
}
