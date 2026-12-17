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
use crate::i18n::tf;

/// Quanto o ponteiro espera no link antes da prévia aparecer.
const DELAY: Duration = Duration::from_millis(400);
/// Quanto a prévia espera depois do ponteiro sair do link, para dar tempo de
/// chegar nela.
const GRACE: Duration = Duration::from_millis(300);
const WIDTH: f32 = 420.;
const HEIGHT: f32 = 300.;

/// Onde a prévia rola: o início, uma seção ou uma posição do texto da nota.
#[derive(Clone)]
pub enum PreviewAt {
    Start,
    Fragment(String),
    /// Deslocamento no arquivo, com o frontmatter.
    Offset(usize),
    /// Linha do arquivo, a partir de 1.
    Line(usize),
}

impl From<Option<String>> for PreviewAt {
    fn from(fragment: Option<String>) -> Self {
        fragment.map_or(Self::Start, Self::Fragment)
    }
}

#[derive(Default)]
pub(super) struct HoverPreview {
    editor: Option<Entity<MarkdownEditor>>,
    /// Onde a prévia aparece; `None` com ela fechada.
    anchor: Option<Bounds<Pixels>>,
    /// A nota mostrada, para os resolvedores do editor.
    location: Option<Rc<RefCell<VaultPath>>>,
    /// A espera pelo atraso; soltá-la a cancela.
    pending: Option<Task<()>>,
    /// A nota e o trecho mostrados, para o clique abri-los.
    target: Option<(VaultPath, Option<String>)>,
    /// A espera para fechar depois de sair do link; soltá-la a cancela.
    closing: Option<Task<()>>,
    /// O ponteiro está sobre a prévia; sair do link então não a fecha.
    card_hovered: bool,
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
        at: impl Into<PreviewAt>,
        anchor: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if !app::settings(cx).editor.hover_preview {
            return;
        }
        let (path, at) = (path.clone(), at.into());
        self.preview.closing = None;
        self.preview.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELAY).await;
            this.update(cx, |this, cx| this.show_preview(&path, &at, anchor, cx))
                .ok();
        }));
    }

    /// Cancela as esperas e fecha a prévia.
    pub fn end_preview(&mut self, cx: &mut Context<Self>) {
        let preview = &mut self.preview;
        preview.target = None;
        preview.card_hovered = false;
        let waiting = preview.pending.take().is_some() | preview.closing.take().is_some();
        if waiting | preview.anchor.take().is_some() {
            cx.notify();
        }
    }

    /// O ponteiro saiu do link: a prévia aberta espera um instante, para dar
    /// tempo de chegar nela.
    pub fn leave_link(&mut self, cx: &mut Context<Self>) {
        if self.preview.anchor.is_none() {
            return self.end_preview(cx);
        }
        if self.preview.card_hovered {
            return;
        }
        self.preview.pending = None;
        self.preview.closing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GRACE).await;
            this.update(cx, |this, cx| this.end_preview(cx)).ok();
        }));
    }

    /// Abre a nota da prévia, no trecho, e a fecha.
    fn open_previewed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.preview.target.clone();
        self.end_preview(cx);
        if let Some((path, fragment)) = target {
            self.navigate(path, fragment, false, window, cx);
        }
    }

    /// O texto da nota e o deslocamento da seção, a partir do índice. `None`
    /// com o índice ainda não pronto ou a nota fora dele.
    fn preview_source(
        &self,
        path: &VaultPath,
        at: &PreviewAt,
        cx: &App,
    ) -> Option<(String, usize)> {
        let index = self.index.read(cx);
        if !index.is_ready() {
            return None;
        }
        // O texto vem do índice, com as edições já indexadas, nunca do disco.
        let data = index.shared();
        let borrowed = data.borrow();
        let full = borrowed.search.content(path)?;
        let text = without_frontmatter(full);
        let fragment = match at {
            PreviewAt::Start => return Some((text.to_owned(), 0)),
            PreviewAt::Offset(_) | PreviewAt::Line(_) => {
                let offset = match at {
                    PreviewAt::Line(line) => full
                        .split_inclusive('\n')
                        .take(line.saturating_sub(1))
                        .map(str::len)
                        .sum(),
                    PreviewAt::Offset(offset) => *offset,
                    _ => 0,
                };
                let start = offset.saturating_sub(full.len() - text.len());
                return Some((text.to_owned(), start.min(text.len())));
            }
            PreviewAt::Fragment(fragment) => fragment,
        };
        Some(section(text, fragment).map_or_else(
            || (fallback(text, path, fragment), 0),
            |range| (text.to_owned(), range.start),
        ))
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
        at: &PreviewAt,
        anchor: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.preview.pending = None;
        let fragment = match at {
            PreviewAt::Fragment(fragment) => Some(fragment.clone()),
            _ => None,
        };
        let target = (path.clone(), fragment);
        let Some(source) = self.preview_source(path, at, cx) else {
            return;
        };
        if self.load_preview_editor(path, source, cx).is_some() {
            self.preview.anchor = Some(anchor);
            self.preview.target = Some(target);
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
    pub(super) fn render_preview(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let (editor, anchor) = (self.preview.editor.clone()?, self.preview.anchor?);
        let zoom = app::settings(cx).appearance.zoom;
        let card = div()
            .id("hover-preview")
            .occlude()
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.preview.card_hovered = *hovered;
                if *hovered {
                    this.preview.closing = None;
                } else {
                    this.end_preview(cx);
                }
            }))
            .on_click(cx.listener(|this, _, window, cx| this.open_previewed(window, cx)))
            // Rolar a prévia não fecha a prévia.
            .on_scroll(|_, _, cx| cx.stop_propagation())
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

/// O texto quando o trecho não existe: o aviso para um `^id`, a nota inteira
/// para o resto.
fn fallback(text: &str, path: &VaultPath, fragment: &str) -> String {
    match fragment
        .rsplit('#')
        .next()
        .and_then(|f| f.strip_prefix('^'))
    {
        Some(id) => missing_block(path, id),
        None => text.to_owned(),
    }
}

fn missing_block(note: &VaultPath, id: &str) -> String {
    tf(
        "preview.block_missing",
        &[("id", id), ("note", note.stem())],
    )
    .to_string()
}
