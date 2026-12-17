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
    let file = fs::canonicalize(file).ok()?;
    recent
        .iter()
        .filter_map(|vault| Some((vault, fs::canonicalize(vault).ok()?)))
        .filter(|(_, canonical)| holds(canonical, &file, case_insensitive))
        .max_by_key(|(_, canonical)| canonical.components().count())
        .map(|(vault, _)| vault.clone())
}

/// A primeira pasta, subindo do arquivo, com `.scriba/` ou `.obsidian/`.
/// Se a mesma pasta tiver as duas, vale a do Scriba. Arquivo que não existe
/// dá `None`.
pub fn marked_root(file: &Path) -> Option<(PathBuf, Marker)> {
    let file = fs::canonicalize(file).ok()?;
    file.ancestors().skip(1).find_map(|dir| {
        let marker = if dir.join(SCRIBA_DIR).is_dir() {
            Marker::Scriba
        } else if dir.join(OBSIDIAN_DIR).is_dir() {
            Marker::Obsidian
        } else {
            return None;
        };
        Some((without_verbatim(dir), marker))
    })
}

/// Se o arquivo está dentro do vault; os dois caminhos já canônicos.
fn holds(vault: &Path, file: &Path, case_insensitive: bool) -> bool {
    if case_insensitive {
        lowercase(file).starts_with(lowercase(vault))
    } else {
        file.starts_with(vault)
    }
}

fn lowercase(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

/// Tira o prefixo `\\?\` que o Windows põe em caminhos canônicos, para a pasta
/// aparecer como o usuário a conhece.
fn without_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

#[cfg(test)]
#[path = "locate_tests.rs"]
mod tests;
