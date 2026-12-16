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
        let mut marks = Vec::new();
        for (key, leaf) in &self.frame.texts {
            let Some(geometry) = self.frame.geometry.get(key) else {
                continue;
            };
            if key & EMBED_LEAF != 0 {
                continue;
            }
            let range = leaf.display.source_range();
            let mut start = range.start;
            let mut number = self.source[..start].matches('\n').count() + 1;
            while start < range.end {
                let position = geometry.position_for_index(leaf.display.to_display(start));
                marks.push((number, position, geometry.line_height()));
                number += 1;
                match self.source[start..range.end].find('\n') {
                    Some(end) => start += end + 1,
                    None => break,
                }
            }
        }
        marks.sort_by_key(|(number, ..)| *number);
        marks
    }

    /// Os números pintados no último quadro, em ordem.
    pub fn line_numbers(&self) -> Vec<usize> {
        self.line_marks().into_iter().map(|(n, ..)| n).collect()
    }

    pub(in crate::editor) fn paint_line_numbers(&self, window: &mut Window, cx: &mut App) {
        let size = self.appearance.font_size * 0.85;
        let color = cx.theme().muted_foreground;
        let font = font(self.mono_family(cx));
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
    }
}
