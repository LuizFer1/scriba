//! Acha o vault de um arquivo aberto fora de um vault: pelos vaults
//! recentes ou pela marca `.scriba/` e `.obsidian/` numa pasta acima.

use std::fs;
use std::path::{Path, PathBuf};

use super::SCRIBA_DIR;

const OBSIDIAN_DIR: &str = ".obsidian";

/// Marca que denuncia a raiz de um vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    Scriba,
    Obsidian,
}

/// O vault recente mais fundo que contém o arquivo. Recentes que não existem
/// mais são ignorados.
pub fn known_vault(file: &Path, recent: &[PathBuf], case_insensitive: bool) -> Option<PathBuf> {
    let file = normalize(&fs::canonicalize(file).ok()?, case_insensitive);
    recent
        .iter()
        .filter_map(|vault| {
            let canonical = fs::canonicalize(vault).ok()?;
            Some((vault, normalize(&canonical, case_insensitive)))
        })
        .filter(|(_, canonical)| file.starts_with(canonical))
        .max_by_key(|(_, canonical)| canonical.components().count())
        .map(|(vault, _)| vault.clone())
}

/// A primeira pasta, subindo do arquivo, com `.scriba/` ou `.obsidian/`.
/// Se a mesma pasta tiver as duas, vale a do Scriba.
pub fn marked_root(file: &Path) -> Option<(PathBuf, Marker)> {
    let file = fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    file.ancestors().skip(1).find_map(|dir| {
        if dir.join(SCRIBA_DIR).is_dir() {
            Some((dir.to_path_buf(), Marker::Scriba))
        } else if dir.join(OBSIDIAN_DIR).is_dir() {
            Some((dir.to_path_buf(), Marker::Obsidian))
        } else {
            None
        }
    })
}

fn normalize(path: &Path, case_insensitive: bool) -> PathBuf {
    if case_insensitive {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path.to_path_buf()
    }
}
