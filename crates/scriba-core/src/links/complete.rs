//! Contexto do autocompletar de links: o que o cursor está digitando.

use std::ops::Range;

use crate::markup::code_ranges;
use crate::search::{match_files, match_text};
use crate::vault::VaultPath;

use super::LinkIndex;
use super::blocks::{BlockInfo, blocks, heading, is_fence, without_frontmatter};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Note,
    /// Título de `note`; vazio é a própria nota.
    Heading {
        note: String,
    },
    /// Bloco `^id` de `note`; vazio é a própria nota.
    Block {
        note: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionContext {
    pub kind: CompletionKind,
    /// O que já foi digitado do trecho sendo completado.
    pub query: String,
    /// Bytes a trocar, a partir do `[[`. Inclui o `]]` que já estiver logo
    /// depois do cursor, pois o texto inserido é o link inteiro.
    pub replace: Range<usize>,
}

/// O link `[[…` aberto antes de `cursor` (em bytes), se houver.
pub fn completion_context(text: &str, cursor: usize) -> Option<CompletionContext> {
    let before = text.get(..cursor)?;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let open = line_start + before.get(line_start..)?.rfind("[[")?;
    let inner = before.get(open + 2..)?;
    if inner.contains("]]") || inner.contains('|') {
        return None;
    }
    let in_code = code_ranges(text)
        .iter()
        .any(|r| r.contains(&open) || (r.start < cursor && cursor < r.end));
    if in_code {
        return None;
    }
    let (kind, query) = match inner.split_once('#') {
        None => (CompletionKind::Note, inner),
        Some((note, rest)) => {
            let note = note.to_owned();
            match rest.strip_prefix('^') {
                Some(id) => (CompletionKind::Block { note }, id),
                None => (
                    CompletionKind::Heading { note },
                    rest.rsplit('#').next().unwrap_or(rest),
                ),
            }
        }
    };
    Some(CompletionContext {
        kind,
        query: query.to_owned(),
        replace: open..close_end(text, cursor),
    })
}

/// Fim do trecho a trocar: depois do `]]` se o que sobra do alvo vem a seguir.
fn close_end(text: &str, cursor: usize) -> usize {
    let Some(line) = text.get(cursor..).and_then(|rest| rest.split('\n').next()) else {
        return cursor;
    };
    match line.find("]]") {
        Some(at) if line.get(..at).is_some_and(is_rest_of_target) => cursor + at + 2,
        _ => cursor,
    }
}

fn is_rest_of_target(s: &str) -> bool {
    !s.contains(['[', ']', '|'])
}

/// Nota sugerida para `[[`; `alias` é o apelido que casou, se foi ele.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteSuggestion {
    pub path: VaultPath,
    pub alias: Option<String>,
    /// Intervalos, em bytes do nome, do caminho ou do apelido que casou.
    pub matches: Vec<Range<usize>>,
}

/// As `limit` melhores notas para `query`, por nome, caminho ou apelido, uma
/// sugestão por nota.
pub fn suggest_notes<'a>(
    index: &LinkIndex,
    notes: impl IntoIterator<Item = &'a VaultPath>,
    query: &str,
    limit: usize,
) -> Vec<NoteSuggestion> {
    let notes: Vec<&VaultPath> = notes.into_iter().filter(|p| p.is_note()).collect();
    let mut found: Vec<(i32, NoteSuggestion)> =
        match_files(query, notes.iter().copied(), usize::MAX)
            .into_iter()
            .map(|m| {
                let suggestion = NoteSuggestion {
                    path: m.path,
                    alias: None,
                    matches: m.matches,
                };
                (m.score, suggestion)
            })
            .collect();
    for path in &notes {
        let aliases = index
            .note(path)
            .map(|data| data.aliases.as_slice())
            .unwrap_or_default();
        for alias in aliases {
            if let Some(m) = match_text(query, alias) {
                let suggestion = NoteSuggestion {
                    path: (*path).clone(),
                    alias: Some(alias.clone()),
                    matches: m.matches,
                };
                found.push((m.score, suggestion));
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    let mut seen = std::collections::HashSet::new();
    found.retain(|(_, s)| seen.insert(s.path.clone()));
    found.truncate(limit);
    found.into_iter().map(|(_, s)| s).collect()
}

/// Títulos de `content` (nível e texto) que casam com `query`, fora de código
/// e do frontmatter.
pub fn suggest_headings(content: &str, query: &str) -> Vec<(usize, String)> {
    let mut fenced = false;
    without_frontmatter(content)
        .lines()
        .filter(|line| {
            fenced ^= is_fence(line);
            !fenced
        })
        .filter_map(heading)
        .filter(|(_, title)| match_text(query, title).is_some())
        .map(|(level, title)| (level, title.to_owned()))
        .collect()
}

/// Blocos de `content` cujo começo casa com `query`, na ordem do texto.
pub fn suggest_blocks(content: &str, query: &str) -> Vec<BlockInfo> {
    let mut found = blocks(content);
    found.retain(|b| match_text(query, &b.text).is_some());
    found
}
