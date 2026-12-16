//! Contexto do autocompletar de links: o que o cursor está digitando.

use std::ops::Range;

use crate::markup::code_ranges;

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
