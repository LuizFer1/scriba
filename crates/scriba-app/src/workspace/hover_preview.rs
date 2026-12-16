//! A prévia de uma nota ao passar o mouse num link (D7, D8): um único editor
//! em Leitura, reaproveitado entre as prévias.
//!
//! Não usa `HoverCard`: ele depende de um elemento-gatilho, e o gatilho aqui é
//! um trecho do texto do editor, só conhecido pelas coordenadas.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::ThemeStyled as _;
use gpui_kit::*;
use scriba_core::links::{LinkKind, section, without_frontmatter};
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::link_target::{Destination, destination};
use super::linking::install_resolvers;
use super::note_view::{NoteMode, configure_editor, new_editor};
use crate::app;
use crate::editor::MarkdownEditor;

/// Quanto o ponteiro espera no link antes da prévia aparecer.
const DELAY: Duration = Duration::from_millis(400);
const WIDTH: f32 = 420.;
const HEIGHT: f32 = 300.;

#[derive(Default)]
pub(super) struct HoverPreview {
    editor: Option<Entity<MarkdownEditor>>,
    /// Onde a prévia aparece; `None` com ela fechada.
    anchor: Option<Bounds<Pixels>>,
    /// A nota mostrada, para os resolvedores do editor.
    location: Option<Rc<RefCell<VaultPath>>>,
    /// A espera pelo atraso; soltá-la a cancela.
    pending: Option<Task<()>>,
}

impl Workspace {
    /// O ponteiro parou num link de `source`. Mostra a nota para onde ele
    /// aponta depois de um instante.
    pub fn preview_link(
        &mut self,
        source: &VaultPath,
        target: &str,
        wiki: bool,
        anchor: Bounds<Pixels>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Destination::Internal { file, fragment } = destination(target, wiki) else {
            return;
        };
        let found = if file.is_empty() {
            Some(source.clone())
        } else {
            let kind = if wiki {
                LinkKind::Wiki
            } else {
                LinkKind::Markdown
            };
            self.index
                .read(cx)
                .data()
                .links
                .resolve(source, &file, kind)
        };
        if let Some(path) = found.filter(VaultPath::is_note) {
            self.preview_note(&path, fragment, anchor, cx);
        }
    }

    /// Mostra `path`, rolada até `fragment`, perto de `anchor`.
    pub fn preview_note(
        &mut self,
        path: &VaultPath,
        fragment: Option<String>,
        anchor: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if !app::settings(cx).editor.hover_preview {
            return;
        }
        let path = path.clone();
        self.preview.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELAY).await;
            this.update(cx, |this, cx| {
                this.show_preview(&path, fragment.as_deref(), anchor, cx)
            })
            .ok();
        }));
    }

    /// Cancela a espera e fecha a prévia.
    pub fn end_preview(&mut self, cx: &mut Context<Self>) {
        let preview = &mut self.preview;
        if preview.pending.take().is_some() | preview.anchor.take().is_some() {
            cx.notify();
        }
    }

    /// O texto da nota e o deslocamento da seção, a partir do índice. `None`
    /// com o índice ainda não pronto ou a nota fora dele.
    fn preview_source(
        &self,
        path: &VaultPath,
        fragment: Option<&str>,
        cx: &App,
    ) -> Option<(String, usize)> {
        let index = self.index.read(cx);
        if !index.is_ready() {
            return None;
        }
        // O texto vem do índice, com as edições já indexadas, nunca do disco.
        let data = index.shared();
        let borrowed = data.borrow();
        let text = without_frontmatter(borrowed.search.content(path)?);
        let start = fragment
            .and_then(|fragment| section(text, fragment))
            .map_or(0, |range| range.start);
        Some((text.to_owned(), start))
    }

    /// Põe o texto no editor reaproveitado, com as opções de agora.
    fn load_preview_editor(
        &mut self,
        path: &VaultPath,
        (text, start): (String, usize),
        cx: &mut Context<Self>,
    ) -> Option<()> {
        let fs = self.fs(cx)?;
        let data = self.index.read(cx).shared();
        let (appearance, zoom) = {
            let settings = app::settings(cx);
            (settings.editor.clone(), settings.appearance.zoom)
        };
        let editor = self
            .preview
            .editor
            .get_or_insert_with(|| new_editor("", NoteMode::Reading, &appearance, cx))
            .clone();
        editor.update(cx, |editor, cx| {
            configure_editor(editor, &appearance, zoom, cx);
            editor.set_text(&text, cx);
            editor.scroll_to_offset(start, cx);
        });
        let location = self
            .preview
            .location
            .get_or_insert_with(|| Rc::new(RefCell::new(path.clone())));
        *location.borrow_mut() = path.clone();
        let deps = (self.store.clone(), self.block_requests.clone());
        let location = location.clone();
        install_resolvers(&editor, data, fs.vault().clone(), location, deps, true, cx);
        Some(())
    }

    fn show_preview(
        &mut self,
        path: &VaultPath,
        fragment: Option<&str>,
        anchor: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.preview.pending = None;
        let Some(source) = self.preview_source(path, fragment, cx) else {
            return;
        };
        if self.load_preview_editor(path, source, cx).is_some() {
            self.preview.anchor = Some(anchor);
            cx.notify();
        }
    }

    pub fn preview_visible(&self) -> bool {
        self.preview.anchor.is_some()
    }

    pub fn preview_text(&self, cx: &App) -> Option<String> {
        let editor = self
            .preview
            .editor
            .as_ref()
            .filter(|_| self.preview_visible());
        editor.map(|editor| editor.read(cx).text().to_owned())
    }

    /// O editor da prévia, o mesmo entre uma prévia e outra.
    pub fn preview_editor_id(&self) -> Option<EntityId> {
        self.preview.editor.as_ref().map(Entity::entity_id)
    }

    pub fn preview_editor(&self) -> Option<&Entity<MarkdownEditor>> {
        self.preview.editor.as_ref()
    }

    /// A prévia aberta, se há uma.
    pub(super) fn render_preview(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let (editor, anchor) = (self.preview.editor.clone()?, self.preview.anchor?);
        let zoom = app::settings(cx).appearance.zoom;
        let card = div()
            .id("hover-preview")
            .occlude()
            .debug_selector(|| "hover-preview".to_owned())
            .popover_style(cx)
            .w(px(WIDTH * zoom))
            .h(px(HEIGHT * zoom))
            .overflow_hidden()
            .child(editor);
        Some(deferred(
            anchored().attach(anchor, Anchor::BottomLeft).child(card),
        ))
    }
}
