//! Entrada de texto da plataforma: digitação, teclas mortas e IME.
//!
//! As posições trocadas com o sistema são em UTF-16.

use std::ops::Range;

use gpui_kit::*;
use scriba_core::preview;

use super::buffer::EditKind;
use super::{EditorMode, MarkdownEditor};

fn to_utf16(text: &str, offset: usize) -> usize {
    text[..offset].chars().map(char::len_utf16).sum()
}

fn from_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        if units >= offset {
            return at;
        }
        units += c.len_utf16();
    }
    text.len()
}

fn range_to_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    to_utf16(text, range.start)..to_utf16(text, range.end)
}

fn range_from_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    from_utf16(text, range.start)..from_utf16(text, range.end)
}

impl MarkdownEditor {
    /// O trecho que uma entrada de texto substitui: o pedido pelo sistema, a
    /// composição aberta ou a seleção.
    fn replaced_range(&self, range_utf16: Option<Range<usize>>) -> Range<usize> {
        range_utf16
            .map(|range| range_from_utf16(self.text(), &range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection())
    }
}

impl EntityInputHandler for MarkdownEditor {
    fn accepts_text_input(&self, window: &mut Window, _: &mut Context<Self>) -> bool {
        self.mode != EditorMode::Reading && self.focus_handle.is_focused(window)
    }

    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = range_from_utf16(self.text(), &range_utf16);
        adjusted.replace(range_to_utf16(self.text(), &range));
        Some(self.text().get(range)?.to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.buffer.selection();
        Some(UTF16Selection {
            range: range_to_utf16(self.text(), &selection.range()),
            reversed: selection.head < selection.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked
            .as_ref()
            .map(|range| range_to_utf16(self.text(), range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.marked.take().is_some() {
            self.buffer.end_group();
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode == EditorMode::Reading {
            return;
        }
        if range_utf16.is_none() && self.marked.is_none() && self.auto_pair(new_text, cx) {
            return;
        }
        let range = self.replaced_range(range_utf16);
        let composing = self.marked.take().is_some();
        self.edit(cx, |buffer| {
            buffer.replace(range, new_text, EditKind::Typing);
            if composing {
                buffer.end_group();
            }
        });
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode == EditorMode::Reading {
            return;
        }
        let range = self.replaced_range(range_utf16);
        let start = self.buffer.clip(range.start);
        self.marked = (!new_text.is_empty()).then(|| start..start + new_text.len());
        let cancelled = new_text.is_empty();
        self.edit(cx, |buffer| {
            buffer.begin_group();
            buffer.replace(range, new_text, EditKind::Typing);
            if let Some(selected) = new_selected_utf16 {
                let selected = range_from_utf16(new_text, &selected);
                buffer.set_selection(start + selected.start, start + selected.end);
            }
            if cancelled {
                buffer.end_group();
            }
        });
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let offset = from_utf16(self.text(), range_utf16.start);
        let unit = preview::unit_at(&self.units, offset);
        let found = self.leaf(unit, window).map(|(geometry, display)| {
            let position = geometry.position_for_index(display.to_display(offset));
            Bounds::new(position, size(px(1.), geometry.line_height()))
        });
        Some(found.unwrap_or_else(|| Bounds::new(element_bounds.origin, size(px(1.), px(20.)))))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let hit = self.hit(point)?;
        Some(to_utf16(self.text(), hit.offset))
    }
}
