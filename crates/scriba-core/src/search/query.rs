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

impl Query {
    pub fn parse(text: &str) -> Self {
        let mut query = Self::default();
        for Token {
            text,
            mut quoted_at,
            ..
        } in tokens(text)
        {
            let mut token = fold(&text);
            // `-x` exclui; `"-x"` entre aspas é texto e um `-` solto some.
            let negated = token.starts_with('-') && quoted_at.is_none_or(|at| at >= 1);
            if negated {
                token.remove(0);
                quoted_at = quoted_at.map(|at| at - 1);
            }
            let (terms, tags, paths) = if negated {
                (
                    &mut query.excluded,
                    &mut query.excluded_tags,
                    &mut query.excluded_paths,
                )
            } else {
                (&mut query.terms, &mut query.tags, &mut query.paths)
            };
            // `"tag:x"` entre aspas é texto, não filtro.
            let filter = |prefix: &str| {
                token
                    .strip_prefix(prefix)
                    .filter(|_| quoted_at.is_none_or(|at| at >= prefix.len()))
            };
            if let Some(tag) = filter("tag:") {
                let tag = tag.trim_start_matches('#').trim_end_matches('/');
                if !tag.is_empty() {
                    tags.push(tag.to_owned());
                }
            } else if let Some(path) = filter("path:") {
                if !path.is_empty() {
                    paths.push(path.to_owned());
                }
            } else if !token.is_empty() {
                terms.push(token);
            }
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
