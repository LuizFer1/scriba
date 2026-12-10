//! O que as vistas usam para ler e mudar notas sem passar por cima do que está
//! aberto. Para abrir uma nota numa posição há [`Workspace::open_at`].

use gpui_kit::{App, Context, Window};
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::fs::FsError;
use super::tabs::Tab;
use crate::app;

impl Workspace {
    fn tab_showing(&self, path: &VaultPath) -> Option<u64> {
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
        let Some(id) = self.tab_showing(path) else {
            let fs = self.fs(cx).ok_or(FsError::NotFound)?;
            let note = fs.read(path)?;
            let text = change(&note.content);
            if text != note.content {
                fs.write(path, &text, &note.stamp)?;
                self.index
                    .update(cx, |index, cx| index.note_saved(path, &text, cx));
            }
            return Ok(());
        };
        let note = self.tab(id).and_then(Tab::note).ok_or(FsError::NotFound)?;
        // Escrever por cima apagaria a escolha que o usuário ainda deve.
        if note.blocked || note.failed {
            return Err(FsError::Conflict);
        }
        let (before, dirty) = (note.document.text().to_owned(), note.document.is_dirty());
        let text = change(&before);
        if text == before {
            return Ok(());
        }
        self.edit_text(id, text, window, cx);
        let keep_unsaved = dirty && !app::settings(cx).autosave;
        if keep_unsaved || self.save_tab(id, window, cx) {
            Ok(())
        } else {
            Err(FsError::Io)
        }
    }
}
