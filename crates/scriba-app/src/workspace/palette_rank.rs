//! Busca da paleta: pontuação, ordem e nota que falta.

use std::collections::HashMap;

use super::{Entry, Section};
use scriba_core::search::{FileMatch, match_files};
use scriba_core::vault::VaultPath;

/// O texto em que a busca de comandos e de pastas procura.
pub(super) fn title(entry: &Entry) -> Option<&str> {
    match entry {
        Entry::Command { title, .. } | Entry::Folder(_, title) => Some(title),
        Entry::Workspace(name) => Some(name),
        _ => None,
    }
}

/// As entradas que casam com `query`, da melhor à pior; sem busca, a ordem dada.
pub(super) fn ranked(query: &str, all: &[Entry]) -> Vec<Entry> {
    let mut found: Vec<(i32, &Entry)> = all
        .iter()
        .filter_map(|entry| Some((fuzzy_score(query, title(entry)?)?, entry)))
        .collect();
    // Estável: sem busca, fica a ordem original.
    found.sort_by_key(|(score, _)| -score);
    found.into_iter().map(|(_, entry)| entry.clone()).collect()
}

/// Se alguma nota casa pelo nome, saem as que só casam pelo caminho: "relat"
/// não traz `Projetos/Lançamento`, cujas letras estão espalhadas pela pasta.
fn by_name_first(mut found: Vec<FileMatch>) -> Vec<FileMatch> {
    let in_name = |found: &FileMatch| {
        let start = found.path.as_str().len() - found.path.name().len();
        found.matches.iter().all(|range| range.start >= start)
    };
    if found.iter().any(in_name) {
        found.retain(in_name);
    }
    found
}

/// As notas que casam com `query`, até `limit`: a melhor pontuação primeiro e,
/// no empate, a ordem de `files`, que vem da modificada por último.
pub(super) fn matched_notes(query: &str, files: &[VaultPath], limit: usize) -> Vec<FileMatch> {
    let order: HashMap<&VaultPath, usize> = files.iter().zip(0..).collect();
    let mut found = by_name_first(match_files(query, files, usize::MAX));
    found.sort_by_key(|found| (-found.score, order[&found.path]));
    found.truncate(limit);
    found
}

/// Onde está o comando `id` entre as linhas das seções.
pub(super) fn command_index(shown: &[Section], id: &str) -> Option<usize> {
    shown
        .iter()
        .flat_map(|(_, entries)| entries)
        .position(|entry| entry.command_id() == Some(id))
}

/// A nota que `query` criaria, se nenhuma tiver esse nome ou caminho.
pub(super) fn missing_note(query: &str, files: &[VaultPath]) -> Option<VaultPath> {
    let query = query.trim();
    let query = query.strip_suffix(".md").unwrap_or(query);
    if query.is_empty() {
        return None;
    }
    let path = VaultPath::new(&format!("{query}.md")).ok()?;
    let wanted = path.as_str().to_lowercase();
    let name = query.to_lowercase();
    let exists = files
        .iter()
        .any(|file| file.as_str().to_lowercase() == wanted || file.stem().to_lowercase() == name);
    (!exists).then_some(path)
}

/// Quão bem `query` casa com `text` como subsequência, ignorando maiúsculas e
/// espaços da busca. Letras seguidas e começos de palavra valem mais.
pub(super) fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let mut from = 0;
    let mut score = 0;
    for wanted in query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
    {
        let at = from + text[from..].iter().position(|c| *c == wanted)?;
        if at == 0 || !text[at - 1].is_alphanumeric() {
            score += 8;
        }
        if at == from && from > 0 {
            score += 5;
        }
        score -= (at - from).min(5) as i32;
        from = at + 1;
    }
    Some(score)
}
