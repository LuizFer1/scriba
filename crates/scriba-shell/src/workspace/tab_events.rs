//! Eventos das notas abertas: links, dobras, título e alterações do texto.

use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::note_view::NoteViewEvent;
use super::tabs::OpenNote;
use crate::app;
use crate::views::host;

impl Workspace {
    /// A nota em foco, salvo se a vista do tipo dela ocupa o lugar do editor.
    pub(super) fn editable_note(&self, cx: &App) -> Option<&OpenNote> {
        let note = self.active_note()?;
        note.custom
            .as_ref()
            .is_none_or(|custom| custom.shows_text(cx))
            .then_some(note)
    }

    pub(super) fn note_event(
        &mut self,
        id: u64,
        event: &NoteViewEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            NoteViewEvent::Link { target, wiki } => {
                self.end_preview(cx);
                // Ctrl+clique abre numa aba nova.
                let new_tab = window.modifiers().secondary(cx);
                self.follow_link(id, target, *wiki, new_tab, window, cx);
            }
            NoteViewEvent::LinkHovered {
                target,
                wiki,
                origin,
                anchor,
            } => self.hover_link_in(id, origin.as_ref(), target, *wiki, *anchor, window, cx),
            NoteViewEvent::HoverEnded => self.leave_link(cx),
            NoteViewEvent::FoldsChanged(lines) => {
                if let Some(path) = self
                    .tab(id)
                    .and_then(|tab| tab.note())
                    .map(|n| n.path.clone())
                {
                    self.remember_folds(&path, lines, cx);
                }
            }
            NoteViewEvent::PropertyTypeChanged { key, ty } => self
                .store
                .update(cx, |store, cx| store.set_type(key, *ty, cx)),
            NoteViewEvent::TitleSubmitted(name) => self.rename_from_title(id, name, window, cx),
            NoteViewEvent::Completed { key } => self.add_block_id_for(id, key, window, cx),
            NoteViewEvent::ImagePasted(image) => self.paste_image(id, image, window, cx),
            NoteViewEvent::Dropped { at, item } => self.drop_on_note(id, *at, item, window, cx),
            _ => {}
        }
        if *event == NoteViewEvent::Changed {
            let Some(view) = self.note_mut(id).map(|note| note.view.clone()) else {
                return;
            };
            let text = view.read(cx).text(cx);
            for host in &self.blocks {
                host.text_changed(id, &text, cx);
            }
            if let Some(note) = self.note_mut(id) {
                note.document.set_text(text);
            }
            self.edited_at = Some(host::now(cx).timestamp());
            if app::settings(cx).autosave {
                self.schedule_save(id, window, cx);
            }
        }
        cx.notify();
    }

    /// O ponteiro parou num link da aba `id`; `origin` é a nota de um embed.
    #[allow(clippy::too_many_arguments)]
    fn hover_link_in(
        &mut self,
        id: u64,
        origin: Option<&VaultPath>,
        target: &str,
        wiki: bool,
        anchor: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source = origin
            .cloned()
            .or_else(|| self.tab(id)?.note().map(|note| note.path.clone()));
        if let Some(source) = source {
            self.preview_link(&source, target, wiki, anchor, window, cx);
        }
    }
}
