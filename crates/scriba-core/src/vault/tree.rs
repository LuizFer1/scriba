//! Listagem do vault em árvore.

use std::fs;
use std::io;
use std::path::Path;

use super::VaultPath;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Folder,
    /// Arquivo `.md`.
    Note,
    /// Qualquer outro arquivo (imagem, PDF…), que notas podem incorporar.
    File,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: VaultPath,
    pub kind: EntryKind,
    /// Vazio para arquivos. Pastas vêm primeiro, depois arquivos, por nome.
    pub children: Vec<Entry>,
}

/// Lê uma pasta. Entradas ocultas (`.obsidian`, `.scriba`, `.git`, `.trash`…),
/// links simbólicos e nomes que não são Unicode ficam de fora. Uma subpasta
/// ilegível aparece vazia, para não esconder o resto do vault.
pub(super) fn read_folder(dir: &Path, parent: Option<&VaultPath>) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let Ok(path) = VaultPath::child(parent, &name) else {
            continue;
        };
        let (kind, children) = if file_type.is_dir() {
            let children = read_folder(&entry.path(), Some(&path)).unwrap_or_default();
            (EntryKind::Folder, children)
        } else if path.is_note() {
            (EntryKind::Note, Vec::new())
        } else {
            (EntryKind::File, Vec::new())
        };
        entries.push(Entry {
            path,
            kind,
            children,
        });
    }
    entries.sort_by_cached_key(|e| {
        (
            e.kind != EntryKind::Folder,
            e.path.name().to_lowercase(),
            e.path.clone(),
        )
    });
    Ok(entries)
}

pub(super) fn collect_files(entries: Vec<Entry>, out: &mut Vec<VaultPath>) {
    for entry in entries {
        if entry.kind == EntryKind::Folder {
            collect_files(entry.children, out);
        } else {
            out.push(entry.path);
        }
    }
}
