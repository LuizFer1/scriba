//! Listagem do vault em árvore.

use std::cmp::Reverse;
use std::fs;
use std::io;
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::VaultPath;
use crate::search::fold_text;

/// Ordem dos arquivos na árvore. Pastas vêm sempre primeiro; empates, pelo nome.
/// Por data, o mais novo vem antes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreeSort {
    #[default]
    Name,
    Modified,
    Created,
}

/// Só lê metadados fora da ordem por nome: a árvore é relida a cada mudança no disco.
/// Sem data de criação no sistema (comum no Linux), vale a de modificação.
fn sort_time(entry: &fs::DirEntry, order: TreeSort) -> Option<SystemTime> {
    if order == TreeSort::Name {
        return None;
    }
    let meta = entry.metadata().ok()?;
    match order {
        TreeSort::Created => meta.created().or_else(|_| meta.modified()).ok(),
        _ => meta.modified().ok(),
    }
}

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
pub(super) fn read_folder(
    dir: &Path,
    parent: Option<&VaultPath>,
    order: TreeSort,
    flat: bool,
) -> io::Result<Vec<Entry>> {
    let mut entries: Vec<(Entry, Option<SystemTime>)> = Vec::new();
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
        if flat && file_type.is_dir() {
            continue;
        }
        let (kind, children) = if file_type.is_dir() {
            let children = read_folder(&entry.path(), Some(&path), order, flat).unwrap_or_default();
            (EntryKind::Folder, children)
        } else if path.is_note() {
            (EntryKind::Note, Vec::new())
        } else {
            (EntryKind::File, Vec::new())
        };
        let time = sort_time(&entry, order);
        let entry = Entry {
            path,
            kind,
            children,
        };
        entries.push((entry, time));
    }
    // Sem diferenciar acentos nem maiúsculas: "Índice" fica entre "Casa" e "Rascunho".
    entries.sort_by_cached_key(|(e, time)| {
        (
            e.kind != EntryKind::Folder,
            Reverse(*time),
            fold_text(e.path.name()),
            e.path.clone(),
        )
    });
    Ok(entries.into_iter().map(|(entry, _)| entry).collect())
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
