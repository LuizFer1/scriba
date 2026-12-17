//! Sintaxe da consulta: termos (E), `"frases"`, `tag:#x`, `path:pasta` e
//! exclusões com `-` (`-termo`, `-tag:x`, `-path:x`).

use super::fold::fold;

/// Um token da consulta: vai até o espaço; entre aspas, os espaços são dele.
pub(super) struct Token<'a> {
    /// O trecho original, com as aspas.
    pub raw: &'a str,
    /// O texto sem as aspas.
    pub text: String,
    /// Posição em `text` onde a primeira aspa abriu, se houve.
    pub quoted_at: Option<usize>,
}

pub(super) fn tokens(text: &str) -> impl Iterator<Item = Token<'_>> {
    let mut rest = text;
    std::iter::from_fn(move || {
        rest = rest.trim_start();
        if rest.is_empty() {
            return None;
        }
        let (mut text, mut quoted_at, mut inside) = (String::new(), None, false);
        let mut end = rest.len();
        for (i, c) in rest.char_indices() {
            if !inside && c.is_whitespace() {
                end = i;
                break;
            }
            if c == '"' {
                inside = !inside;
                quoted_at.get_or_insert(text.len());
            } else {
                text.push(c);
            }
        }
        let raw = &rest[..end];
        rest = &rest[end..];
        Some(Token {
            raw,
            text,
            quoted_at,
        })
    })
}

/// Partes da consulta, já normalizadas.
#[derive(Debug, Default)]
pub(super) struct Query {
    pub terms: Vec<String>,
    pub tags: Vec<String>,
    pub paths: Vec<String>,
    pub excluded: Vec<String>,
    pub excluded_tags: Vec<String>,
    pub excluded_paths: Vec<String>,
}

/// O que um token é na consulta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Term,
    Tag,
    Path,
}

/// Um token já entendido: o tipo, se exclui, e o valor normalizado (sem o
/// `-` e sem o prefixo do filtro).
struct Part {
    kind: Kind,
    negated: bool,
    value: String,
}

fn classify(text: &str, quoted_at: Option<usize>) -> Part {
    let mut token = fold(text);
    let mut quoted_at = quoted_at;
    // `-x` exclui; `"-x"` entre aspas é texto e um `-` solto some.
    let negated = token.starts_with('-') && quoted_at.is_none_or(|at| at >= 1);
    if negated {
        token.remove(0);
        quoted_at = quoted_at.map(|at| at - 1);
    }
    // `"tag:x"` entre aspas é texto, não filtro.
    let filter = |prefix: &str| {
        token
            .strip_prefix(prefix)
            .filter(|_| quoted_at.is_none_or(|at| at >= prefix.len()))
            .map(str::to_owned)
    };
    let (kind, value) = if let Some(tag) = filter("tag:") {
        let tag = tag.trim_start_matches('#').trim_end_matches('/');
        (Kind::Tag, tag.to_owned())
    } else if let Some(path) = filter("path:") {
        (Kind::Path, path)
    } else {
        (Kind::Term, token)
    };
    Part {
        kind,
        negated,
        value,
    }
}

/// As partes da consulta como foram escritas, para mostrar.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct QueryParts<'a> {
    /// Termos e frases que incluem.
    pub terms: Vec<&'a str>,
    /// As pastas de `path:` que incluem, sem o prefixo.
    pub paths: Vec<&'a str>,
    /// Os filtros reconhecidos (`tag:`, `path:`, com ou sem `-`).
    pub filters: Vec<&'a str>,
    /// A consulta sem os `path:` que incluem.
    pub without_paths: String,
}

/// Separa `text` em termos e filtros, mantendo o texto de cada um.
pub fn query_parts(text: &str) -> QueryParts<'_> {
    let mut parts = QueryParts::default();
    let mut kept = Vec::new();
    for token in tokens(text) {
        let part = classify(&token.text, token.quoted_at);
        if part.value.is_empty() {
            continue;
        }
        match (part.kind, part.negated) {
            (Kind::Term, negated) => {
                if !negated {
                    parts.terms.push(token.raw);
                }
            }
            (Kind::Path, false) => {
                let at = token.raw.find(':').map_or(0, |at| at + 1);
                parts.paths.push(&token.raw[at..]);
                parts.filters.push(token.raw);
                continue;
            }
            _ => parts.filters.push(token.raw),
        }
        kept.push(token.raw);
    }
    parts.without_paths = kept.join(" ");
    parts
}

impl Query {
    pub fn parse(text: &str) -> Self {
        let mut query = Self::default();
        for token in tokens(text) {
            let Part {
                kind,
                negated,
                value,
            } = classify(&token.text, token.quoted_at);
            if value.is_empty() {
                continue;
            }
            let list = match (kind, negated) {
                (Kind::Term, false) => &mut query.terms,
                (Kind::Tag, false) => &mut query.tags,
                (Kind::Path, false) => &mut query.paths,
                (Kind::Term, true) => &mut query.excluded,
                (Kind::Tag, true) => &mut query.excluded_tags,
                (Kind::Path, true) => &mut query.excluded_paths,
            };
            list.push(value);
        }
        query
    }

    pub fn is_empty(&self) -> bool {
        [
            &self.terms,
            &self.tags,
            &self.paths,
            &self.excluded,
            &self.excluded_tags,
            &self.excluded_paths,
        ]
        .iter()
        .all(|part| part.is_empty())
    }
}
