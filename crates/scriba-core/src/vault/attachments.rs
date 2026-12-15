//! Destino de um anexo novo, conforme a configuração do vault (D38).

use serde::{Deserialize, Serialize};

use super::VaultPath;

/// Onde os anexos novos são gravados.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentLocation {
    /// Na raiz do vault.
    #[default]
    VaultRoot,
    /// Numa pasta fixa do vault.
    Folder,
    /// Na pasta da nota.
    NoteFolder,
    /// Numa subpasta da pasta da nota.
    NoteSubfolder,
}

/// Caminho do anexo `file_name` para a nota `note`. `folder` só vale em
/// `Folder` e `NoteSubfolder`; vazia ou saindo do vault, devolve `None`.
pub fn attachment_path(
    note: &VaultPath,
    file_name: &str,
    location: AttachmentLocation,
    folder: &str,
) -> Option<VaultPath> {
    if file_name.is_empty() || file_name == "." || file_name.contains(['/', '\\']) {
        return None;
    }
    let configured = || VaultPath::new(folder.trim_matches(['/', '\\'])).ok();
    let parent = match location {
        AttachmentLocation::VaultRoot => None,
        AttachmentLocation::Folder => Some(configured()?),
        AttachmentLocation::NoteFolder => note.parent(),
        AttachmentLocation::NoteSubfolder => {
            Some(VaultPath::child(note.parent().as_ref(), configured()?.as_str()).ok()?)
        }
    };
    VaultPath::child(parent.as_ref(), file_name).ok()
}
