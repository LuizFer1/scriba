//! Sintaxe da consulta: termos (E), `"frases"`, `tag:#x`, `path:pasta` e
//! exclusões com `-` (`-termo`, `-tag:x`, `-path:x`).

use super::fold::fold;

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
        let mut chars = text.chars().peekable();
        loop {
            while chars.next_if(|c| c.is_whitespace()).is_some() {}
            if chars.peek().is_none() {
                return query;
            }
            // Um token vai até o espaço; entre aspas, os espaços são dele.
            let mut token = String::new();
            let mut quoted_at = None;
            let mut inside = false;
            while let Some(c) = chars.next_if(|c| inside || !c.is_whitespace()) {
                if c == '"' {
                    inside = !inside;
                    quoted_at.get_or_insert(token.len());
                } else {
                    token.push(c);
                }
            }
            let mut token = fold(&token);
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
