//! Colar: uma URL sobre a seleção vira link; `paste_plain` cola o texto cru.

use scriba_core::paste::link_over_selection;

use super::*;

impl MarkdownEditor {
    pub(super) fn paste_clipboard(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = clipboard_text(cx) else {
            let image = clipboard_image(cx).filter(|_| self.mode != EditorMode::Reading);
            if let Some(image) = image {
                cx.emit(MarkdownEditorEvent::ImagePasted(image));
            }
            return;
        };
        let range = self.selection();
        let link = link_over_selection(self.buffer.text().get(range.clone()).unwrap_or(""), &text);
        match link {
            Some(link) => self.edit(cx, |buffer| buffer.replace(range, &link, EditKind::Other)),
            None => self.edit(cx, |buffer| buffer.paste(&text)),
        }
    }

    /// Cola só o texto: não transforma a URL e ignora imagem.
    pub fn paste_plain(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = clipboard_text(cx) {
            self.edit(cx, |buffer| buffer.paste(&text));
        }
    }
}

fn clipboard_image(cx: &App) -> Option<Image> {
    let item = cx.read_from_clipboard()?;
    item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => Some(image.clone()),
        _ => None,
    })
}

fn clipboard_text(cx: &App) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}
