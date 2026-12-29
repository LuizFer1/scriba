//! Trocar trechos da nota em foco numa edição só, com o cursor no mesmo lugar
//! do texto.

use std::ops::Range;

use gpui_kit::{Context, Window};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::fs::FsError;

use crate::notices::fail;
use crate::speeches::{apply, shifted};

/// Faz na nota em foco as trocas que `change` diz, e avisa se ela não as
/// aceita. Diz se a nota mudou como pedido.
pub(super) fn edit(
    workspace: &mut Workspace,
    change: impl FnOnce(&str) -> Vec<(Range<usize>, String)>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> bool {
    let (Some(note), Some(editor)) = (workspace.active_path(), workspace.active_editor(cx)) else {
        return true;
    };
    let cursor = editor.read(cx).selection();
    let mut edits = Vec::new();
    let change = |text: &str| {
        edits = change(text);
        apply(text, &edits)
    };
    match workspace.edit_note(&note, change, window, cx) {
        // Uma gravação que falha deixa a mudança no editor: ela entrou.
        Ok(()) | Err(FsError::Io) => {}
        Err(_) => {
            fail("speakers.failed", window, cx);
            return false;
        }
    }
    let cursor = shifted(cursor.start, &edits)..shifted(cursor.end, &edits);
    editor.update(cx, |editor, cx| editor.select(cursor, cx));
    true
}
