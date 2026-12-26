//! Abrir um arquivo ou pasta de fora (A1 a A5, A10): o vault a que o arquivo
//! pertence vem antes de tratá-lo como avulso.

use std::path::{Path, PathBuf};

use gpui_kit::*;
use scriba_core::vault::{Marker, VaultPath, known_vault, marked_root};

use super::Workspace;
use super::file_kinds::file_kinds;
use super::fs::VaultFs;
use super::obsidian_prompt::standalone_remembered;
use super::panels::VaultMode;
use super::tabs::Then;
use crate::app;
use crate::i18n::tf;

impl Workspace {
    /// Abre um arquivo ou pasta vindo de fora (linha de comando ou outra
    /// instância).
    pub fn open_external(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        if path.is_dir() {
            self.switch_vault(path, VaultMode::Normal, None, window, cx);
        } else if !path.is_file() {
            let message = tf("error.path", &[("path", &path.display().to_string())]);
            self.toast_error(message, window, cx);
        } else if !self.open_inside(&path, window, cx) {
            self.open_file_elsewhere(path, window, cx);
        }
    }

    /// A1: o arquivo está no vault aberto; abre a aba ou foca a que já existe.
    pub(super) fn open_inside(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let standalone = self.vault.read(cx).mode.is_standalone();
        let kinds = file_kinds(cx);
        let note = self
            .fs(cx)
            .and_then(|fs| relative_canonical(&fs, path))
            .filter(|note| note.is_note() || kinds.of(note).is_some())
            .filter(|note| !standalone || note.parent().is_none());
        match note {
            Some(note) => {
                self.open_note(&note, false, window, cx);
                true
            }
            None => false,
        }
    }

    /// Se `vault` é a pasta já aberta (comparação canônica).
    fn is_current_root(&self, vault: &Path, cx: &App) -> bool {
        let Some(fs) = self.fs(cx) else {
            return false;
        };
        match (
            std::fs::canonicalize(fs.root()),
            std::fs::canonicalize(vault),
        ) {
            (Ok(open), Ok(vault)) => open == vault,
            _ => false,
        }
    }

    /// Arquivo fora do vault aberto: vault conhecido (A2), pasta com `.scriba/`
    /// (A3), pasta com `.obsidian/` (A4, pergunta) ou, sem vault, só o arquivo (A5).
    fn open_file_elsewhere(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let recent = app::settings(cx).recent_vaults.clone();
        let vault = known_vault(&path, &recent, cfg!(windows)).or_else(|| {
            marked_root(&path)
                .filter(|(_, marker)| *marker == Marker::Scriba)
                .map(|(root, _)| root)
        });
        if let Some(vault) = vault {
            if self.is_current_root(&vault, cx) {
                return;
            }
            let then: Then = Box::new(move |this, window, cx| {
                this.open_inside(&path, window, cx);
            });
            return self.switch_vault_then(vault, VaultMode::Normal, Some(then), window, cx);
        }
        match marked_root(&path) {
            Some((root, Marker::Obsidian)) if !standalone_remembered(&root, cx) => {
                self.ask_obsidian(path, root, window, cx)
            }
            _ => self.open_standalone(path, window, cx),
        }
    }

    /// A5: só o arquivo, no modo restrito da pasta onde ele está.
    pub(super) fn open_standalone(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return;
        };
        let note = VaultPath::new(&name.to_string_lossy())
            .ok()
            .filter(VaultPath::is_note);
        self.switch_vault(parent.to_owned(), VaultMode::Standalone, note, window, cx);
    }
}

/// O caminho da nota no vault; se a grafia difere (atalho, nome curto, caixa),
/// compara as formas canônicas.
fn relative_canonical(fs: &VaultFs, path: &Path) -> Option<VaultPath> {
    fs.relative(path).or_else(|| {
        let file = std::fs::canonicalize(path).ok()?;
        let root = std::fs::canonicalize(fs.root()).ok()?;
        fs.relative(&fs.root().join(file.strip_prefix(root).ok()?))
    })
}
