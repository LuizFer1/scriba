//! Ações e atalhos do editor.

use gpui_kit::*;

use super::{complete, find};

actions!(
    scriba_editor,
    [
        Backspace,
        Delete,
        BackspaceWord,
        DeleteWord,
        Enter,
        LineBreak,
        Indent,
        Outdent,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        Home,
        End,
        SelectHome,
        SelectEnd,
        DocumentStart,
        DocumentEnd,
        SelectDocumentStart,
        SelectDocumentEnd,
        PageUp,
        PageDown,
        SelectPageUp,
        SelectPageDown,
        SelectAll,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
    ]
);

pub(super) const KEY_CONTEXT: &str = "ScribaEditor";

struct KeysBound;

impl Global for KeysBound {}

/// Registra os atalhos do editor uma vez por aplicação.
pub(super) fn bind_keys(cx: &mut App) {
    if cx.has_global::<KeysBound>() {
        return;
    }
    cx.set_global(KeysBound);
    cx.bind_keys(find::key_bindings());
    macro_rules! keys {
        ($($key:literal => $action:ident),* $(,)?) => {
            cx.bind_keys([$(KeyBinding::new($key, $action, Some(KEY_CONTEXT))),*]);
        };
    }
    keys![
        "backspace" => Backspace,
        "shift-backspace" => Backspace,
        "delete" => Delete,
        "ctrl-backspace" => BackspaceWord,
        "ctrl-delete" => DeleteWord,
        "enter" => Enter,
        "shift-enter" => LineBreak,
        "tab" => Indent,
        "shift-tab" => Outdent,
        "left" => Left,
        "right" => Right,
        "up" => Up,
        "down" => Down,
        "shift-left" => SelectLeft,
        "shift-right" => SelectRight,
        "shift-up" => SelectUp,
        "shift-down" => SelectDown,
        "ctrl-left" => WordLeft,
        "ctrl-right" => WordRight,
        "ctrl-shift-left" => SelectWordLeft,
        "ctrl-shift-right" => SelectWordRight,
        "home" => Home,
        "end" => End,
        "shift-home" => SelectHome,
        "shift-end" => SelectEnd,
        "ctrl-home" => DocumentStart,
        "ctrl-end" => DocumentEnd,
        "ctrl-shift-home" => SelectDocumentStart,
        "ctrl-shift-end" => SelectDocumentEnd,
        "pageup" => PageUp,
        "pagedown" => PageDown,
        "shift-pageup" => SelectPageUp,
        "shift-pagedown" => SelectPageDown,
        "ctrl-a" => SelectAll,
        "ctrl-c" => Copy,
        "ctrl-insert" => Copy,
        "ctrl-x" => Cut,
        "shift-delete" => Cut,
        "ctrl-v" => Paste,
        "shift-insert" => Paste,
        "ctrl-z" => Undo,
        "ctrl-y" => Redo,
        "ctrl-shift-z" => Redo,
    ];
    // Depois das teclas do editor: na lista aberta, o contexto próprio vence.
    cx.bind_keys(complete::key_bindings());
}
