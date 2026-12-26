//! As ocorrências de uma busca do vault marcadas na nota aberta: fundo suave
//! na altura do texto, contorno de 1 px na cor de destaque e o texto na cor
//! normal, também sobre links.

use std::ops::Range;

use gpui_kit::base::text::editor_host::LeafGeometry;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use scriba_core::preview::DisplayText;

use super::MarkdownEditor;
use crate::theme::metrics::{FOUND_RADIUS, FOUND_RING};

impl MarkdownEditor {
    /// Destaca `ranges`, as ocorrências de uma busca do vault, até a próxima edição.
    pub fn mark_found(&mut self, ranges: Vec<Range<usize>>, cx: &mut Context<Self>) {
        self.found = ranges;
        cx.notify();
    }

    /// As marcas em `display`, no texto exibido. Com a barra de busca da nota
    /// aberta valem as ocorrências dela, não estas.
    pub(super) fn found_in(&self, display: &DisplayText) -> Vec<Range<usize>> {
        if self.find.is_some() {
            return Vec::new();
        }
        let source = display.source_range();
        self.found
            .iter()
            .filter(|range| range.start < source.end && range.end > source.start)
            .map(|range| display.to_display(range.start)..display.to_display(range.end))
            .filter(|range| !range.is_empty())
            .collect()
    }

    /// Pinta as marcas sob o texto, com a geometria deste quadro.
    pub(super) fn paint_found(&self, window: &mut Window, cx: &App) {
        if self.found.is_empty() || self.frame.revision != self.revision {
            return;
        }
        let (fill, ring) = (crate::theme::found(cx), cx.theme().ring);
        // Só as folhas da nota aberta; as de embeds têm outra origem.
        let leaves = self
            .frame
            .texts
            .iter()
            .filter(|(_, text)| text.origin.is_none())
            .filter_map(|(key, text)| Some((self.frame.geometry.get(key)?, &text.display)));
        for (geometry, display) in leaves {
            for range in self.found_in(display) {
                for bounds in line_boxes(geometry, &display.text, range) {
                    window.paint_quad(quad(
                        bounds.dilate(px(FOUND_RING)),
                        px(FOUND_RADIUS),
                        fill,
                        px(FOUND_RING),
                        ring,
                        BorderStyle::Solid,
                    ));
                }
            }
        }
    }
}

/// Uma caixa por linha que `range` ocupa, na altura do texto (sem a entrelinha).
fn line_boxes(geometry: &LeafGeometry, text: &str, range: Range<usize>) -> Vec<Bounds<Pixels>> {
    let (line, height) = (geometry.line_height(), geometry.caret_height());
    let leaf = geometry.bounds();
    let span = |from: Point<Pixels>, right: Pixels| {
        Bounds::from_corners(
            point(from.x, from.y + (line - height) / 2.),
            point(right, from.y + (line + height) / 2.),
        )
    };
    let Some(found) = text.get(range.clone()) else {
        return Vec::new();
    };
    let mut boxes = Vec::new();
    let mut from = geometry.position_for_index(range.start);
    let mut to = from;
    for (at, c) in found.char_indices() {
        let next = geometry.position_for_index(range.start + at + c.len_utf8());
        // Quebrou a linha: esta caixa vai até a margem, a próxima começa nela.
        if next.y != to.y {
            boxes.push(span(from, leaf.right()));
            from = point(leaf.left(), next.y);
        }
        to = next;
    }
    boxes.push(span(from, to.x));
    boxes
}
