//! Autocompletar de `[[`: provedor de sugestões, estado da lista e teclado.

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
        state.open = None;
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
            cx.notify();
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
