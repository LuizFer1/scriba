//! Sintaxe da consulta: termos (E), `"frases"`, `tag:#x` e `path:pasta`.

use super::fold::fold;

/// Partes da consulta, já normalizadas.
#[derive(Debug, Default)]
pub(super) struct Query {
    pub terms: Vec<String>,
    pub tags: Vec<String>,
    pub paths: Vec<String>,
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
            let token = fold(&token);
            // `"tag:x"` entre aspas é texto, não filtro.
            let filter = |prefix: &str| {
                token
                    .strip_prefix(prefix)
                    .filter(|_| quoted_at.is_none_or(|at| at >= prefix.len()))
            };
            if let Some(tag) = filter("tag:") {
                let tag = tag.trim_start_matches('#').trim_end_matches('/');
                if !tag.is_empty() {
                    query.tags.push(tag.to_owned());
                }
            } else if let Some(path) = filter("path:") {
                if !path.is_empty() {
                    query.paths.push(path.to_owned());
                }
            } else if !token.is_empty() {
                query.terms.push(token);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty() && self.tags.is_empty() && self.paths.is_empty()
    }
}
