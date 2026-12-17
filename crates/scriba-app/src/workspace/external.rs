//! Pedidos de fora: o que a linha de comando e outra instância pedem para abrir.

use std::path::Path;

use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use crate::i18n::tf;

impl Workspace {
    /// Abre um arquivo ou pasta vindo de fora (linha de comando ou outra
    /// instância). Um arquivo fora do vault atual abre sua pasta, avulsa.
    pub fn open_external(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        if path.is_dir() {
            self.switch_vault(path, false, None, window, cx);
            return;
        }
        if !path.is_file() {
            let message = tf("error.path", &[("path", &path.display().to_string())]);
            self.toast_error(message, window, cx);
            return;
        }
        // O caminho canônico do vault é o que vale para comparar.
        if let Some(fs) = self.fs(cx)
            && let Some(note) = fs.relative(&path)
            && (note.is_note() || note.is_base())
        {
            self.open_note(&note, false, window, cx);
            return;
        }
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return;
        };
        let note = VaultPath::new(&name.to_string_lossy())
            .ok()
            .filter(VaultPath::is_note);
        self.switch_vault(parent.to_owned(), true, note, window, cx);
    }
}
