//! Autocompletar de `[[`: provedor de sugestões, estado da lista e teclado.

use std::cell::Cell;
use std::ops::Range;

use gpui_kit::component::{ActiveTheme as _, ThemeStyled as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::links::{CompletionContext, completion_context};

use super::buffer::EditKind;
use super::{EditorMode, MarkdownEditor, MarkdownEditorEvent};

actions!(
    scriba_completion,
    [
        CompletionNext,
        CompletionPrevious,
        CompletionAccept,
        CompletionDismiss
    ]
);

pub(super) const COMPLETION_CONTEXT: &str = "ScribaCompletion";

pub(super) fn key_bindings() -> [KeyBinding; 5] {
    let context = Some(COMPLETION_CONTEXT);
    [
        KeyBinding::new("down", CompletionNext, context),
        KeyBinding::new("up", CompletionPrevious, context),
        KeyBinding::new("enter", CompletionAccept, context),
        KeyBinding::new("tab", CompletionAccept, context),
        KeyBinding::new("escape", CompletionDismiss, context),
    ]
}

/// Uma sugestão da lista.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: SharedString,
    pub detail: Option<SharedString>,
    /// O que entra no lugar de [`CompletionContext::replace`].
    pub insert: String,
    /// Identifica o item para quem escuta [`MarkdownEditorEvent::CompletionAccepted`].
    pub key: Option<SharedString>,
}

type Provider = Box<dyn Fn(&CompletionContext, &App) -> Vec<CompletionItem>>;

struct OpenList {
    context: CompletionContext,
    items: Vec<CompletionItem>,
    selected: usize,
}

/// O provedor e a lista aberta, se houver.
#[derive(Default)]
pub(super) struct Completion {
    provider: Option<Provider>,
    open: Option<OpenList>,
    /// Início do `[[` fechado com Esc, que não reabre enquanto for editado.
    dismissed: Option<usize>,
    scroll: UniformListScrollHandle,
    /// Última âncora conhecida, para a lista não sumir quando o quadro está defasado.
    anchor: Cell<Option<Point<Pixels>>>,
}

impl Completion {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

impl MarkdownEditor {
    /// Quem sugere os itens do `[[…`: recebe o que foi digitado e devolve a
    /// lista, já ordenada. Sem provedor, a lista nunca abre.
    pub fn set_completion_provider(
        &mut self,
        provider: impl Fn(&CompletionContext, &App) -> Vec<CompletionItem> + 'static,
    ) {
        self.completion.provider = Some(Box::new(provider));
    }

    /// Os rótulos da lista aberta.
    pub fn completion_items(&self) -> Vec<SharedString> {
        self.completion.open.as_ref().map_or_else(Vec::new, |open| {
            open.items.iter().map(|item| item.label.clone()).collect()
        })
    }

    pub fn completion_selected(&self) -> Option<usize> {
        self.completion.open.as_ref().map(|open| open.selected)
    }

    /// Abre, atualiza ou fecha a lista conforme o `[[` sob o cursor.
    pub(super) fn refresh_completion(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.completion;
        let was_open = state.open.take().is_some();
        if state.provider.is_none() {
            return;
        }
        let context = (self.mode != EditorMode::Reading)
            .then(|| completion_context(self.buffer.text(), self.buffer.selection().head))
            .flatten();
        let Some(context) = context else {
            state.dismissed = None;
            return cx.notify();
        };
        if state.dismissed == Some(context.replace.start) {
            return;
        }
        state.dismissed = None;
        let items = state
            .provider
            .as_ref()
            .map_or_else(Vec::new, |p| p(&context, cx));
        if !items.is_empty() {
            if !was_open {
                state.anchor.set(None);
            }
            state.scroll.scroll_to_item(0, ScrollStrategy::Top);
            state.open = Some(OpenList {
                context,
                items,
                selected: 0,
            });
        }
        cx.notify();
    }

    pub(super) fn close_completion(&mut self, cx: &mut Context<Self>) {
        self.completion.open = None;
        self.completion.dismissed = None;
        cx.notify();
    }

    pub(super) fn completion_next(
        &mut self,
        _: &CompletionNext,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.completion_step(true, cx);
    }

    pub(super) fn completion_previous(
        &mut self,
        _: &CompletionPrevious,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.completion_step(false, cx);
    }

    pub(super) fn completion_accept(
        &mut self,
        _: &CompletionAccept,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.accept_completion(cx);
    }

    pub(super) fn completion_dismiss(
        &mut self,
        _: &CompletionDismiss,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_completion(cx);
    }

    fn completion_step(&mut self, down: bool, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.completion.open {
            let last = open.items.len() - 1;
            open.selected = if down {
                (open.selected + 1).min(last)
            } else {
                open.selected.saturating_sub(1)
            };
            self.completion
                .scroll
                .scroll_to_item(open.selected, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    /// O primeiro item visível da lista, para saber se a rolagem acompanha a seleção.
    pub fn completion_top(&self) -> usize {
        let scrolled = -self.completion.scroll.0.borrow().base_handle.offset().y;
        (scrolled / self.completion_row_height()).round().max(0.) as usize
    }

    fn pick_completion(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(mut open) = self.completion.open.take() {
            open.selected = ix;
            self.insert_completion(open, cx);
        }
    }

    fn dismiss_completion(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.completion.open.take() {
            self.completion.dismissed = Some(open.context.replace.start);
            cx.notify();
        }
    }

    fn accept_completion(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.completion.open.take() else {
            return;
        };
        self.insert_completion(open, cx);
    }

    fn insert_completion(&mut self, open: OpenList, cx: &mut Context<Self>) {
        let Some(item) = open.items.into_iter().nth(open.selected) else {
            return cx.notify();
        };
        self.edit(cx, |buffer| {
            buffer.replace(open.context.replace, &item.insert, EditKind::Other);
        });
        if let Some(key) = item.key {
            cx.emit(MarkdownEditorEvent::CompletionAccepted { key });
        }
    }
}

const MAX_ROWS: usize = 8;

impl MarkdownEditor {
    fn completion_row_height(&self) -> Pixels {
        self.appearance.font_size * 1.8
    }

    /// A lista flutuante sob o cursor. Não toma o foco, que fica no editor.
    pub(super) fn render_completion(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let open = self.completion.open.as_ref()?;
        // O quadro só conhece o cursor depois de pintado: tenta de novo no próximo.
        let fresh = self.bounds_for_offset(self.buffer.selection().head);
        if let Some(cursor) = fresh {
            self.completion.anchor.set(Some(cursor.bottom_left()));
        } else if self.frame.revision != self.revision {
            // Mantém a âncora antiga e pede outro quadro para alcançar o cursor.
            window.request_animation_frame();
        }
        let Some(anchor) = self.completion.anchor.get() else {
            window.request_animation_frame();
            return None;
        };
        let size = self.appearance.font_size;
        let row_height = self.completion_row_height();
        let rows = open.items.len().min(MAX_ROWS);
        let theme = cx.theme();
        let (selection, muted) = (theme.selection, theme.muted_foreground);
        let entries: Vec<_> = open
            .items
            .iter()
            .map(|item| (item.label.clone(), item.detail.clone()))
            .collect();
        let selected = open.selected;
        let rows_list = uniform_list(
            "completion-rows",
            entries.len(),
            cx.processor(move |_, range: Range<usize>, _, cx| {
                range
                    .filter_map(|ix| Some((ix, entries.get(ix)?.clone())))
                    .map(|(ix, (label, detail))| {
                        let pick = cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.pick_completion(ix, cx)
                        });
                        let row = Row {
                            label,
                            detail,
                            selected: ix == selected,
                        };
                        completion_row(ix, row, (selection, muted, row_height), pick)
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.completion.scroll)
        .h(row_height * rows as f32);
        let list = div()
            .id("completion-list")
            .occlude()
            .debug_selector(|| "completion-list".to_owned())
            .popover_style(cx)
            .w(size * 22.)
            .p(size * 0.25)
            .text_size(size)
            .child(rows_list);
        Some(deferred(
            anchored().position(anchor).snap_to_window().child(list),
        ))
    }
}

struct Row {
    label: SharedString,
    detail: Option<SharedString>,
    selected: bool,
}

fn completion_row(
    ix: usize,
    row: Row,
    (selection, muted, row_height): (Hsla, Hsla, Pixels),
    pick: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(("completion-row", ix))
        .debug_selector(move || format!("completion-row-{ix}"))
        .h(row_height)
        .w_full()
        .px(row_height * 0.28)
        .flex()
        .items_center()
        .gap(row_height * 0.33)
        .rounded(row_height * 0.14)
        .cursor_pointer()
        .when(row.selected, |div| div.bg(selection))
        .on_mouse_down(MouseButton::Left, pick)
        .child(div().flex_initial().min_w_0().truncate().child(row.label))
        .children(row.detail.map(|detail| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(muted)
                .child(detail)
        }))
        .into_any_element()
}
