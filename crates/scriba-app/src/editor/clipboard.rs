//! Área de transferência: copiar e recortar.

use super::*;

impl MarkdownEditor {
    pub(super) fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection();
        if !range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buffer.text()[range].to_owned(),
            ));
        }
    }

    pub(super) fn cut(&mut self, action: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection();
        if self.mode == EditorMode::Reading || range.is_empty() {
            return;
        }
        self.copy(&Copy, window, cx);
        let _ = action;
        self.edit(cx, |buffer| buffer.replace(range, "", EditKind::Other));
    }

    /// Copia o conteúdo do bloco de código sob o cursor, sem as cercas.
    pub fn copy_code_block(&mut self, cx: &mut Context<Self>) {
        self.copy_code_unit(preview::unit_at(&self.units, self.cursor()), cx);
    }

    /// Copia o bloco de código da unidade `unit`, sem as cercas.
    pub(super) fn copy_code_unit(&mut self, unit: usize, cx: &mut Context<Self>) {
        let Some(unit) = self
            .units
            .get(unit)
            .filter(|u| matches!(u.kind, UnitKind::Code { .. }))
        else {
            return;
        };
        let Some(text) = self.buffer.text().get(unit.range.clone()) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(
            preview::code_body(text).to_string(),
        ));
    }
}
