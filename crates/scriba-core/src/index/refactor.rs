//! Mover ou renomear no disco levando junto os links das outras notas.

use crate::links::{NoteEdits, apply_edits};
use crate::vault::{Vault, VaultError, VaultPath};

use super::{FileMeta, IndexData, moves_for};

/// O que um movimento fez.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveReport {
    pub moved: VaultPath,
    /// Links reescritos.
    pub links: usize,
    /// Notas gravadas com links reescritos.
    pub notes: usize,
    /// As notas gravadas, para quem precisa avisar da mudança.
    pub rewritten: Vec<VaultPath>,
    /// Notas que mudaram no disco ou não puderam ser gravadas; seus links
    /// ficam como estavam.
    pub failed: Vec<VaultPath>,
}

/// Move `from` (nota, anexo ou pasta) para `to`, reescreve os links das outras
/// notas e atualiza `data`. Uma nota que falha não impede as demais.
pub fn move_with_links(
    vault: &Vault,
    data: &mut IndexData,
    from: &VaultPath,
    to: &VaultPath,
) -> Result<MoveReport, VaultError> {
    let to = vault.can_move(from, to)?;
    let moves = moves_for(&data.files_under(from), from, &to);
    let edits = data.links.rename_edits(&moves);
    let moved = vault.move_to(from, &to)?;
    data.rename_paths(from, &moved);
    let mut report = MoveReport {
        moved,
        links: 0,
        notes: 0,
        rewritten: Vec::new(),
        failed: Vec::new(),
    };
    for note in edits {
        match rewrite(vault, data, &note) {
            Ok(()) => {
                report.links += note.edits.len();
                report.notes += 1;
                report.rewritten.push(note.path);
            }
            Err(_) => {
                // O índice volta a refletir o que está no disco.
                refresh(vault, data, &note.path);
                report.failed.push(note.path);
            }
        }
    }
    Ok(report)
}

fn rewrite(vault: &Vault, data: &mut IndexData, note: &NoteEdits) -> Result<(), VaultError> {
    let read = vault.read(&note.path)?;
    let text = apply_edits(&read.content, &note.edits)
        .map_err(|_| VaultError::Conflict(note.path.clone()))?;
    vault.write(&note.path, &text, &read.stamp)?;
    let meta = FileMeta::read(vault.root(), &note.path, text.len() as u64);
    data.put(&note.path, Some(&text), meta);
    Ok(())
}

fn refresh(vault: &Vault, data: &mut IndexData, path: &VaultPath) {
    if let Ok(read) = vault.read(path) {
        let meta = FileMeta::read(vault.root(), path, read.content.len() as u64);
        data.put(path, Some(&read.content), meta);
    }
}
