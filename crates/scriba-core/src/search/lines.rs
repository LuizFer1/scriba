//! Todas as linhas de uma nota que batem com a consulta, para mostrar os
//! achados agrupados por nota.

use std::ops::Range;

use super::fold::Folded;
use super::query::Query;
use super::{SearchIndex, clip, frontmatter_lines};
use crate::vault::VaultPath;

/// Linhas mostradas por nota, no máximo.
const MAX_LINES: usize = 50;

/// Uma linha achada, já sem a marcação de lista e de link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineHit {
    /// A partir de 1, como em [`super::SearchHit::line`].
    pub line: usize,
    pub snippet: String,
    /// Intervalos achados, em bytes de `snippet`.
    pub matches: Vec<Range<usize>>,
    pub clipped_start: bool,
    pub clipped_end: bool,
}

/// O texto que a linha mostra: sem título, citação, marcador de lista ou
/// caixa de tarefa à frente, e `[[destino|nome]]` como `nome`.
fn plain(line: &str) -> String {
    let mut text = line.trim_start();
    for prefix in ["#", ">"] {
        let rest = text.trim_start_matches(prefix);
        if rest.len() < text.len() && rest.starts_with(' ') {
            text = rest.trim_start();
        }
    }
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let marker = if digits > 0 { &text[digits..] } else { text };
    for bullet in ["- ", "* ", "+ ", ". ", ") "] {
        if (digits > 0) == bullet.starts_with(['.', ')'])
            && let Some(rest) = marker.strip_prefix(bullet)
        {
            text = rest.trim_start();
            break;
        }
    }
    for task in ["[ ] ", "[x] ", "[X] "] {
        if let Some(rest) = text.strip_prefix(task) {
            text = rest;
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find("[[") {
        let Some(close) = rest[open..].find("]]").map(|at| open + at) else {
            break;
        };
        out.push_str(&rest[..open]);
        let link = &rest[open + 2..close];
        let shown = match link.split_once('|') {
            Some((_, alias)) => alias,
            None => link,
        };
        out.push_str(shown);
        rest = &rest[close + 2..];
    }
    out.push_str(rest);
    out
}

impl SearchIndex {
    /// As linhas do corpo de `path` com algum termo de `query`, em ordem.
    /// Consultas só de filtros não têm linhas.
    pub fn lines(&self, path: &VaultPath, query: &str) -> Vec<LineHit> {
        let query = Query::parse(query);
        let Some(doc) = self.docs.get(path) else {
            return Vec::new();
        };
        let skip = frontmatter_lines(&doc.content);
        doc.content
            .split('\n')
            .zip(doc.folded.split('\n'))
            .enumerate()
            .skip(skip)
            .filter(|(_, (_, folded))| {
                query
                    .terms
                    .iter()
                    .any(|term| folded.contains(term.as_str()))
            })
            .take(MAX_LINES)
            .map(|(number, (line, _))| {
                let text = plain(line.trim_end_matches('\r'));
                let matches = Folded::new(&text).find_all(&query.terms);
                let (snippet, matches, clipped_start, clipped_end) = clip(&text, matches);
                LineHit {
                    line: number + 1,
                    snippet,
                    matches,
                    clipped_start,
                    clipped_end,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(path: &str) -> VaultPath {
        VaultPath::new(path).unwrap()
    }

    #[test]
    fn marks_and_links_are_dropped_from_the_shown_line() {
        assert_eq!(
            plain("- Texto do [[Lançamento]]: fim"),
            "Texto do Lançamento: fim"
        );
        assert_eq!(plain("  1. [x] ver [[a#b|o b]]"), "ver o b");
        assert_eq!(plain("## Título"), "Título");
        assert_eq!(plain("-sem espaço"), "-sem espaço");
        assert_eq!(plain("10 reais"), "10 reais");
    }

    #[test]
    fn every_body_line_with_a_term_is_listed() {
        let mut index = SearchIndex::default();
        let note = "---\nProjetos: \"[[Lançamento]]\"\n---\n# R\n\n- Texto do [[Lançamento]]: a\n- nada\n- outro lançamento\n";
        index.update(&p("r.md"), note);
        let lines = index.lines(&p("r.md"), "lancamento tag:x");
        let shown: Vec<(usize, &str)> = lines
            .iter()
            .map(|hit| (hit.line, &hit.snippet[hit.matches[0].clone()]))
            .collect();
        assert_eq!(shown, [(6, "Lançamento"), (8, "lançamento")]);
        assert_eq!(lines[0].snippet, "Texto do Lançamento: a");
        assert!(index.lines(&p("r.md"), "tag:x").is_empty());
    }
}
