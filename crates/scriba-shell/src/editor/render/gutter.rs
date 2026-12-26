//! Números de linha da Fonte: um por linha de origem, no recuo à esquerda do
//! texto, na posição que a geometria do quadro dá ao começo de cada linha.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use super::EMBED_LEAF;
use crate::editor::{EditorMode, MarkdownEditor};

/// Largura do recuo, em múltiplos do tamanho da fonte.
pub(super) const WIDTH: f32 = 3.5;
/// Espaço entre o número e o texto, em múltiplos do tamanho da fonte.
const GAP: f32 = 0.75;

impl MarkdownEditor {
    pub(super) fn shows_line_numbers(&self) -> bool {
        self.options.line_numbers && self.mode == EditorMode::Source
    }

    /// Número e posição (borda esquerda do texto, topo) de cada linha de
    /// origem desenhada no último quadro. Uma linha quebrada conta uma vez.
    fn line_marks(&self) -> Vec<(usize, Point<Pixels>, Pixels)> {
        if !self.shows_line_numbers() || self.frame.revision != self.revision {
            return Vec::new();
        }
        let mut leaves: Vec<_> = self
            .frame
            .texts
            .iter()
            .filter(|(key, _)| **key & EMBED_LEAF == 0)
            .filter_map(|(key, leaf)| Some((leaf, self.frame.geometry.get(key)?)))
            .collect();
        leaves.sort_by_key(|(leaf, _)| leaf.display.source_range().start);
        let mut marks: Vec<(usize, Point<Pixels>, Pixels)> = Vec::new();
        // Newlines before `scanned`, counted incrementally between leaves.
        let (mut scanned, mut newlines) = (0, 0);
        for (leaf, geometry) in leaves {
            let range = leaf.display.source_range();
            if range.start > scanned {
                let Some(gap) = self.source.get(scanned..range.start) else {
                    continue;
                };
                newlines += gap.matches('\n').count();
                scanned = range.start;
            }
            let mut number = newlines + 1;
            let mut start = range.start;
            loop {
                let position = geometry.position_for_index(leaf.display.to_display(start));
                if marks.last().is_none_or(|(last, ..)| *last < number) {
                    marks.push((number, position, geometry.line_height()));
                }
                number += 1;
                let Some(rest) = self.source.get(start..range.end) else {
                    break;
                };
                match rest.find('\n') {
                    Some(end) if start + end + 1 < range.end => start += end + 1,
                    _ => break,
                }
            }
        }
        marks
    }

    /// Os números pintados no último quadro, com o topo de cada um, em ordem.
    pub fn line_numbers(&self) -> Vec<(usize, Pixels)> {
        self.line_marks()
            .into_iter()
            .map(|(n, p, _)| (n, p.y))
            .collect()
    }

    pub(in crate::editor) fn paint_line_numbers(
        &self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let size = self.appearance.font_size * 0.85;
        let color = cx.theme().muted_foreground;
        let font = font(self.mono_family(cx));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for (number, position, line_height) in self.line_marks() {
                let text = number.to_string();
                let run = TextRun {
                    len: text.len(),
                    font: font.clone(),
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = window
                    .text_system()
                    .shape_line(text.into(), size, &[run], None);
                let origin = point(
                    position.x - self.appearance.font_size * GAP - shaped.width,
                    position.y,
                );
                // Falha de pintura de um número não deve derrubar o quadro.
                shaped
                    .paint(origin, line_height, TextAlign::Left, None, window, cx)
                    .ok();
            }
        });
    }
}
