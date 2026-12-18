//! Busca full-text em memória e quick switcher (D40).
//!
//! Cada nota guarda uma cópia normalizada (sem maiúsculas nem acentos), e a
//! busca a percorre inteira: não há índice invertido para manter.

mod block;
mod fold;
mod fuzzy;
mod lines;
mod mentions;
mod query;

#[cfg(test)]
mod exclusion_tests;
#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use crate::links::extract;
use crate::vault::VaultPath;

pub use block::{BlockQuery, block_query};
pub use fold::fold as fold_text;
pub use fuzzy::{FileMatch, TextMatch, match_files, match_text};
pub use lines::LineHit;
pub use mentions::{Mention, Mentions, mentioned_notes, unlinked_mentions};

use fold::{Folded, fold};
use query::Query;
pub use query::{QueryParts, query_parts};

/// Largura máxima de um trecho, em caracteres, e quanto vem antes do achado.
const SNIPPET: usize = 160;
const LEAD: usize = 40;
/// Ocorrências por termo que ainda contam para a ordem.
const MAX_COUNT: usize = 20;

/// Onde a busca achou a nota, do mais relevante para o menos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchRank {
    Title,
    Heading,
    Body,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub path: VaultPath,
    pub rank: MatchRank,
    /// Intervalos achados no nome da nota ([`VaultPath::stem`]).
    pub title_matches: Vec<Range<usize>>,
    /// Linha do trecho, a partir de 1: a que tem mais termos ou, se só o nome
    /// bate, a primeira com texto.
    pub line: usize,
    pub snippet: String,
    /// Intervalos achados, em bytes de `snippet`.
    pub matches: Vec<Range<usize>>,
    pub clipped_start: bool,
    pub clipped_end: bool,
}

#[derive(Clone, Debug)]
struct Doc {
    content: String,
    /// `content` normalizado, com as mesmas linhas.
    folded: String,
    title: String,
    path: String,
    /// Linhas (a partir de 0) que são títulos, em ordem.
    headings: Vec<usize>,
    /// Texto dos títulos, para ordenar sem percorrer as linhas.
    heading_text: String,
    tags: Vec<String>,
}

/// Número de linhas ocupadas pelo frontmatter.
fn frontmatter_lines(text: &str) -> usize {
    let mut lines = text.split('\n').map(str::trim_end);
    if lines.next() != Some("---") {
        return 0;
    }
    lines
        .position(|line| matches!(line, "---" | "..."))
        .map_or(0, |end| end + 2)
}

fn is_heading(line: &str) -> bool {
    let text = line.trim_start_matches(' ');
    let level = text.len() - text.trim_start_matches('#').len();
    line.len() - text.len() < 4
        && (1..=6).contains(&level)
        && text[level..].chars().next().is_none_or(char::is_whitespace)
}

fn headings(folded: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut fence = None;
    for (number, line) in folded
        .split('\n')
        .enumerate()
        .skip(frontmatter_lines(folded))
    {
        let marker = ["```", "~~~"]
            .into_iter()
            .find(|m| line.trim_start().starts_with(m));
        match (fence, marker) {
            (None, Some(open)) => fence = Some(open),
            (Some(open), Some(close)) if open == close => fence = None,
            (None, None) if is_heading(line) => found.push(number),
            _ => {}
        }
    }
    found
}

fn set_names(doc: &mut Doc, path: &VaultPath) {
    doc.title = fold(path.stem());
    doc.path = fold(path.as_str());
}

/// Corta `line` em torno do primeiro achado.
fn clip(line: &str, matches: Vec<Range<usize>>) -> (String, Vec<Range<usize>>, bool, bool) {
    let starts: Vec<usize> = line.char_indices().map(|(i, _)| i).collect();
    if starts.len() <= SNIPPET {
        return (line.to_owned(), matches, false, false);
    }
    let first = matches.first().map_or(0, |m| m.start);
    let first = starts.partition_point(|&i| i < first);
    let from = first.saturating_sub(LEAD).min(starts.len() - SNIPPET);
    let start = starts[from];
    let end = starts.get(from + SNIPPET).copied().unwrap_or(line.len());
    let matches = matches
        .into_iter()
        .filter(|m| m.start >= start && m.start < end)
        .map(|m| m.start - start..m.end.min(end) - start)
        .collect();
    (
        line[start..end].to_owned(),
        matches,
        start > 0,
        end < line.len(),
    )
}

fn hit(path: &VaultPath, doc: &Doc, rank: MatchRank, terms: &[String]) -> SearchHit {
    let mut best: Option<((usize, bool), usize)> = None;
    for (number, line) in doc.folded.split('\n').enumerate() {
        let found = terms.iter().filter(|t| line.contains(t.as_str())).count();
        if found == 0 {
            continue;
        }
        let key = (found, doc.headings.binary_search(&number).is_ok());
        if best.is_none_or(|(current, _)| key > current) {
            best = Some((key, number));
        }
    }
    let number = best.map_or_else(
        || {
            let skip = frontmatter_lines(&doc.content);
            let mut lines = doc.content.split('\n').skip(skip);
            lines
                .position(|l| !l.trim().is_empty())
                .map_or(0, |i| i + skip)
        },
        |(_, number)| number,
    );
    let line = doc.content.split('\n').nth(number).unwrap_or("");
    let line = line.trim_end_matches('\r').trim_start_matches('\u{feff}');
    let matches = Folded::new(line).find_all(terms);
    let (snippet, matches, clipped_start, clipped_end) = clip(line, matches);
    SearchHit {
        path: path.clone(),
        rank,
        title_matches: Folded::new(path.stem()).find_all(terms),
        line: number + 1,
        snippet,
        matches,
        clipped_start,
        clipped_end,
    }
}

/// Onde os termos de `query` (sem os filtros) aparecem em `text`, ignorando
/// acentos e maiúsculas, em bytes de `text`.
pub fn find_terms(text: &str, query: &str) -> Vec<Range<usize>> {
    Folded::new(text).find_all(&Query::parse(query).terms)
}

/// O que a busca guarda de uma nota, montado sem tocar no índice.
#[derive(Debug)]
pub struct Prepared(Doc);

impl Prepared {
    /// `tags` são as de [`crate::links::NoteData::all_tags`].
    pub fn new(path: &VaultPath, content: String, tags: &[String]) -> Self {
        let folded = fold(&content);
        let headings = headings(&folded);
        let mut wanted = headings.iter().peekable();
        let mut heading_text = String::new();
        for (number, line) in folded.split('\n').enumerate() {
            if wanted.next_if_eq(&&number).is_some() {
                heading_text.push_str(line);
                heading_text.push('\n');
            }
        }
        let mut doc = Doc {
            tags: tags.iter().map(|t| fold(t)).collect(),
            content,
            folded,
            title: String::new(),
            path: String::new(),
            headings,
            heading_text,
        };
        set_names(&mut doc, path);
        Self(doc)
    }
}

/// Índice de busca de um vault. Não faz E/S: quem lê entrega o conteúdo.
#[derive(Clone, Debug, Default)]
pub struct SearchIndex {
    docs: BTreeMap<VaultPath, Arc<Doc>>,
}

impl SearchIndex {
    /// Indexa uma nota nova ou alterada.
    pub fn update(&mut self, path: &VaultPath, content: &str) {
        let tags = extract(content).all_tags();
        self.insert(path, Prepared::new(path, content.to_owned(), &tags));
    }

    /// Guarda uma nota preparada, talvez noutra thread.
    pub fn insert(&mut self, path: &VaultPath, prepared: Prepared) {
        self.docs.insert(path.clone(), Arc::new(prepared.0));
    }

    pub fn remove(&mut self, path: &VaultPath) {
        self.docs.remove(path);
    }

    pub fn rename(&mut self, old: &VaultPath, new: &VaultPath) {
        if let Some(mut doc) = self.docs.remove(old) {
            set_names(Arc::make_mut(&mut doc), new);
            self.docs.insert(new.clone(), doc);
        }
    }

    /// O texto que o índice guarda da nota.
    pub fn content(&self, path: &VaultPath) -> Option<&str> {
        self.docs.get(path).map(|doc| doc.content.as_str())
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// Notas que atendem a todas as partes da consulta, as mais relevantes
    /// primeiro: nome, depois título interno, depois corpo. Aceita `"frase"`,
    /// `tag:#x` e `path:pasta`. Um `-` antes de termo, `tag:` ou `path:` exclui
    /// as notas que o têm (`-"frase"` também); só exclusões devolvem as notas
    /// restantes, com o trecho na primeira linha com texto. `keep` recusa
    /// notas antes do limite.
    pub fn search(
        &self,
        query: &str,
        limit: usize,
        keep: impl Fn(&VaultPath) -> bool,
    ) -> Vec<SearchHit> {
        let query = Query::parse(query);
        if query.is_empty() {
            return Vec::new();
        }
        let mut ranked = Vec::new();
        'docs: for (path, doc) in &self.docs {
            if !keep(path) {
                continue;
            }
            let has_tag = |wanted: &String| {
                doc.tags.iter().any(|tag| {
                    tag.strip_prefix(wanted.as_str())
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                })
            };
            let rejected = query.excluded_tags.iter().any(has_tag)
                || query.excluded_paths.iter().any(|p| doc.path.contains(p))
                || query
                    .excluded
                    .iter()
                    .any(|x| doc.title.contains(x) || doc.folded.contains(x));
            if rejected
                || !query.tags.iter().all(has_tag)
                || !query.paths.iter().all(|p| doc.path.contains(p))
            {
                continue;
            }
            let (mut in_title, mut in_heading, mut count) = (0, 0, 0);
            for term in &query.terms {
                let title = doc.title.contains(term);
                let found = doc.folded.match_indices(term).take(MAX_COUNT).count();
                if !title && found == 0 {
                    continue 'docs;
                }
                in_title += usize::from(title);
                in_heading += usize::from(doc.heading_text.contains(term));
                count += found;
            }
            let rank = match (in_title, in_heading) {
                (0, 0) => MatchRank::Body,
                (0, _) => MatchRank::Heading,
                _ => MatchRank::Title,
            };
            let key = (Reverse(in_title), Reverse(in_heading), Reverse(count), path);
            ranked.push((key, rank, doc));
        }
        ranked.sort_unstable_by_key(|&(key, ..)| key);
        // Os trechos só são montados para o que será mostrado.
        ranked
            .into_iter()
            .take(limit)
            .map(|((.., path), rank, doc)| hit(path, doc, rank, &query.terms))
            .collect()
    }
}
