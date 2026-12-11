//! Área de transferência: copiar, recortar e colar.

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

    pub(super) fn paste_clipboard(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.edit(cx, |buffer| buffer.paste(&text));
        }
    }
}
