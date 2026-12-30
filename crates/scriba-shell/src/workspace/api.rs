//! O que as vistas usam para ler e mudar notas sem passar por cima do que está
//! aberto. Para abrir uma nota numa posição há [`Workspace::open_at`].

use gpui_kit::{App, Context, Entity, Window};
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::fs::FsError;
use super::store::VaultStore;
use super::tabs::Tab;
use crate::app;
use crate::editor::MarkdownEditor;

/// Faz o editor consultar, no `types.json` do vault, o tipo de cada propriedade.
pub(super) fn bind_property_types(
    editor: &Entity<MarkdownEditor>,
    store: &Entity<VaultStore>,
    cx: &mut App,
) {
    let store = store.clone();
    editor.update(cx, |editor, _| {
        editor.set_property_type_provider(move |key, cx| store.read(cx).type_of(key));
    });
}

impl Workspace {
    /// Acrescenta uma propriedade à nota em foco (o comando `properties.add`).
    pub fn add_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.active_editor(cx) {
            editor.update(cx, |editor, cx| editor.add_properties(cx));
            self.focus_active(window, cx);
        }
    }

    pub(super) fn tab_showing(&self, path: &VaultPath) -> Option<u64> {
        self.panes
            .iter()
            .find(|tab| tab.note().is_some_and(|note| note.path == *path))
            .map(|tab| tab.id)
    }

    /// O texto atual da nota: o da aba, com o que ainda não foi gravado, ou o do
    /// disco. Sem o BOM e com os fins de linha do arquivo, que é a mesma base de
    /// posições dos índices e de [`Workspace::open_at`].
    pub fn read_note(&self, path: &VaultPath, cx: &App) -> Result<String, FsError> {
        let open = self.tab_showing(path).and_then(|id| self.tab(id));
        match open.and_then(Tab::note) {
            Some(note) => Ok(note.document.text().to_owned()),
            None => {
                let fs = self.fs(cx).ok_or(FsError::NotFound)?;
                Ok(fs.read(path)?.content)
            }
        }
    }

    /// Cria a nota, e as pastas que faltarem, com `content`; nunca sobrescreve.
    /// Devolve o caminho com as pastas na grafia do disco. Para avisar de uma
    /// falha há [`Workspace::create_with`].
    pub fn create_note(
        &mut self,
        path: &VaultPath,
        content: &str,
        cx: &mut Context<Self>,
    ) -> Result<VaultPath, FsError> {
        let fs = self.fs(cx).ok_or(FsError::NotFound)?;
        let path = fs.create_note_at(path, content)?;
        self.refresh_tree(cx);
        self.index
            .update(cx, |index, cx| index.note_saved(&path, content, cx));
        Ok(path)
    }

    /// Reescreve uma nota que já existe: `change` recebe o texto atual (o de
    /// [`Workspace::read_note`]) e devolve o novo, igual para não mexer em nada.
    ///
    /// Com a nota aberta, a mudança entra no editor como uma edição, que o
    /// Ctrl+Z desfaz, e a nota é gravada; no salvamento manual, uma aba que já
    /// tinha alterações continua por salvar. Os índices são atualizados.
    ///
    /// Uma nota aberta à espera de uma decisão (conflito, gravação que falhou)
    /// não é mexida: devolve [`FsError::Conflict`].
    ///
    /// Chame de dentro de um evento, com a janela atualizada
    /// (`workspace.update(cx, …)`), nunca durante `build` ou `render`.
    pub fn edit_note(
        &mut self,
        path: &VaultPath,
        change: impl FnOnce(&str) -> String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), FsError> {
        self.edit_note_keeping(path, |text| (change(text), None), window, cx)
    }

    /// Como [`Workspace::edit_note`]; `change` pode apontar um trecho novo do
    /// texto que o Ctrl+Z não deve tirar (o `id` de uma tarefa). O resto da
    /// mudança continua a poder ser desfeito.
    pub fn edit_note_keeping(
        &mut self,
        path: &VaultPath,
        change: impl FnOnce(&str) -> (String, Option<String>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), FsError> {
        let Some(id) = self.tab_showing(path) else {
            let fs = self.fs(cx).ok_or(FsError::NotFound)?;
            let note = fs.read(path)?;
            let (text, _) = change(&note.content);
            if text != note.content {
                fs.write(path, &text, &note.stamp)?;
                self.index
                    .update(cx, |index, cx| index.note_saved(path, &text, cx));
            }
            return Ok(());
        };
        self.flush_and_schedule(id, window, cx);
        let note = self.tab(id).and_then(Tab::note).ok_or(FsError::NotFound)?;
        // Escrever por cima apagaria a escolha que o usuário ainda deve.
        if note.blocked || note.failed {
            return Err(FsError::Conflict);
        }
        let (before, dirty) = (note.document.text().to_owned(), note.document.is_dirty());
        let (text, keep) = change(&before);
        if text == before {
            return Ok(());
        }
        let kept = keep.and_then(|token| split_off(&before, &text, &token));
        match kept {
            Some((base, at, chunk)) => {
                if base != before {
                    self.edit_text(id, base, window, cx);
                }
                self.insert_permanent(id, at, &chunk, text, cx);
            }
            None => self.edit_text(id, text, window, cx),
        }
        let keep_unsaved = dirty && !app::settings(cx).autosave;
        if keep_unsaved || self.save_tab(id, window, cx) {
            Ok(())
        } else {
            Err(FsError::Io)
        }
    }
}

/// Separa de `text` o `token` que `before` não tinha, com os espaços antes
/// dele: devolve o texto sem o trecho, onde ele entra e o trecho.
fn split_off(before: &str, text: &str, token: &str) -> Option<(String, usize, String)> {
    if token.is_empty() || before.contains(token) {
        return None;
    }
    let found = text.find(token)?;
    let at = text[..found].trim_end_matches(' ').len();
    let chunk = text[at..found + token.len()].to_owned();
    let base = format!("{}{}", &text[..at], &text[found + token.len()..]);
    Some((base, at, chunk))
}
