//! Menções sem link: trechos que citam uma nota pelo nome sem apontar para ela.
//!
//! Os nomes são o `stem` da nota e seus apelidos; a comparação ignora
//! maiúsculas e acentos (o `fold` da busca) e exige palavra inteira.

use std::collections::HashSet;
use std::ops::Range;

use super::fold::{Folded, fold};
use super::{Doc, SearchIndex};
use crate::links::{LinkIndex, without_frontmatter};
use crate::markup::code_ranges;
use crate::vault::VaultPath;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mention {
    pub path: VaultPath,
    /// Intervalo em bytes do conteúdo da nota.
    pub range: Range<usize>,
    pub text: String,
    /// Linha, a partir de 1, e o texto dela.
    pub line: usize,
    pub context: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mentions {
    pub found: Vec<Mention>,
    /// Há mais menções além do limite.
    pub more: bool,
}

/// Menções a `target` em notas sem link para ela, até `limit` no total. As
/// notas vêm em ordem de caminho e cada uma, em ordem de posição.
pub fn unlinked_mentions(
    search: &SearchIndex,
    links: &LinkIndex,
    target: &VaultPath,
    keep: impl Fn(&VaultPath) -> bool,
    limit: usize,
) -> Mentions {
    let names = names(links, target);
    let mut result = Mentions::default();
    for (path, doc) in &search.docs {
        if path == target || !keep(path) || !names.iter().any(|n| doc.folded.contains(n)) {
            continue;
        }
        let scan = Scan::new(doc, links.note(path).map(|n| &n.links[..]));
        for range in scan.find(&names) {
            if result.found.len() == limit {
                result.more = true;
                return result;
            }
            result.found.push(mention(path, &doc.content, range));
        }
    }
    result
}

/// Notas do vault citadas pelo nome no texto de `source` sem link dela, com as
/// menções (no conteúdo de `source`), em ordem de caminho; no máximo `limit`
/// notas. O `bool` diz se havia mais.
pub fn mentioned_notes(
    search: &SearchIndex,
    links: &LinkIndex,
    source: &VaultPath,
    keep: impl Fn(&VaultPath) -> bool,
    limit: usize,
) -> (Vec<(VaultPath, Vec<Mention>)>, bool) {
    let Some(doc) = search.docs.get(source) else {
        return (Vec::new(), false);
    };
    let linked: HashSet<VaultPath> = links
        .outgoing(source)
        .into_iter()
        .filter_map(|o| o.resolved)
        .collect();
    let present: HashSet<&str> = words(&doc.folded).collect();
    let scan = Scan::new(doc, links.note(source).map(|n| &n.links[..]));
    let mut found = Vec::new();
    for path in search.docs.keys() {
        if path == source || linked.contains(path) || !keep(path) {
            continue;
        }
        let names: Vec<String> = names(links, path)
            .into_iter()
            .filter(|n| words(n).next().is_none_or(|w| present.contains(w)))
            .collect();
        if names.is_empty() {
            continue;
        }
        let ranges = scan.find(&names);
        if ranges.is_empty() {
            continue;
        }
        if found.len() == limit {
            return (found, true);
        }
        let mentions = ranges.into_iter().map(|r| mention(source, &doc.content, r));
        found.push((path.clone(), mentions.collect()));
    }
    (found, false)
}

/// Palavras (sequências alfanuméricas) de um texto.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

/// Nomes procurados, dobrados e sem repetição nem vazios.
fn names(links: &LinkIndex, target: &VaultPath) -> Vec<String> {
    let aliases = links.note(target).map(|n| n.aliases.as_slice());
    let mut names: Vec<String> = std::iter::once(target.stem())
        .chain(aliases.unwrap_or_default().iter().map(String::as_str))
        .map(|name| fold(name.trim()))
        .filter(|name| !name.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Texto de uma nota preparado para procurar nomes: o que depende só dela
/// (corpo, trechos a pular, texto dobrado) é feito uma vez.
struct Scan<'a> {
    content: &'a str,
    body: usize,
    skip: Vec<Range<usize>>,
    folded: Folded<'a>,
}

impl<'a> Scan<'a> {
    fn new(doc: &'a Doc, links: Option<&[crate::links::Link]>) -> Self {
        let content = doc.content.as_str();
        let skip = code_ranges(content)
            .into_iter()
            .chain(links.unwrap_or_default().iter().map(|l| l.range.clone()))
            .collect();
        Scan {
            content,
            body: content.len() - without_frontmatter(content).len(),
            skip,
            folded: Folded::new(content),
        }
    }

    /// Intervalos das menções válidas dos nomes, em ordem e sem sobreposição.
    fn find(&self, names: &[String]) -> Vec<Range<usize>> {
        let mut found: Vec<Range<usize>> = Vec::new();
        for name in names {
            for (at, matched) in self.folded.text.match_indices(name.as_str()) {
                let range = self.folded.source_range(at, at + matched.len());
                let free = range.start >= self.body
                    && whole_word(self.content, &range)
                    && !self
                        .skip
                        .iter()
                        .any(|s| s.start < range.end && range.start < s.end);
                if free {
                    found.push(range);
                }
            }
        }
        found.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
        found.dedup_by(|next, kept| next.start < kept.end);
        found
    }
}

/// Nenhum dos vizinhos do trecho é alfanumérico.
fn whole_word(content: &str, range: &Range<usize>) -> bool {
    let before = content[..range.start].chars().next_back();
    let after = content[range.end..].chars().next();
    !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
}

fn mention(path: &VaultPath, content: &str, range: Range<usize>) -> Mention {
    let line_start = content[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let line_end = content[range.end..]
        .find('\n')
        .map_or(content.len(), |i| range.end + i);
    Mention {
        path: path.clone(),
        text: content[range.clone()].to_owned(),
        line: content[..range.start].matches('\n').count() + 1,
        context: content[line_start..line_end]
            .trim_end_matches('\r')
            .to_owned(),
        range,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(path: &str) -> VaultPath {
        VaultPath::new(path).unwrap()
    }

    fn run(
        target: &str,
        notes: &[(&str, &str)],
        keep: impl Fn(&VaultPath) -> bool,
        limit: usize,
    ) -> (Mentions, Vec<(String, String)>) {
        let (mut search, mut links) = (SearchIndex::default(), LinkIndex::default());
        for (path, content) in notes {
            search.update(&p(path), content);
            links.update_note(&p(path), content);
        }
        let found = unlinked_mentions(&search, &links, &p(target), keep, limit);
        let texts = found
            .found
            .iter()
            .map(|m| (m.path.to_string(), m.text.clone()))
            .collect();
        (found, texts)
    }

    fn texts(target: &str, notes: &[(&str, &str)]) -> Vec<String> {
        run(target, notes, |_| true, 50)
            .1
            .into_iter()
            .map(|t| t.1)
            .collect()
    }

    const ATLAS: (&str, &str) = ("Projeto Atlas.md", "");

    #[test]
    fn matches_ignoring_case_and_accents() {
        let notes = [ATLAS, ("a.md", "veja projeto atlas e PROJETO ATLAS.")];
        assert_eq!(
            texts("Projeto Atlas.md", &notes),
            ["projeto atlas", "PROJETO ATLAS"]
        );
        let notes = [("Ação.md", ""), ("a.md", "uma ação, outra AÇÃO e acao")];
        assert_eq!(texts("Ação.md", &notes), ["ação", "AÇÃO", "acao"]);
    }

    #[test]
    fn requires_whole_words() {
        let notes = [
            ATLAS,
            ("a.md", "projeto atlasx, xprojeto atlas, projeto atlas1"),
        ];
        assert!(texts("Projeto Atlas.md", &notes).is_empty());
        let notes = [ATLAS, ("a.md", "(projeto atlas), projeto atlas.")];
        assert_eq!(texts("Projeto Atlas.md", &notes).len(), 2);
    }

    #[test]
    fn skips_links_code_and_frontmatter() {
        let body = "[[Projeto Atlas]] [x](Projeto%20Atlas.md) `projeto atlas`\n\
                    ```\nprojeto atlas\n```\n";
        let notes = [
            ATLAS,
            ("a.md", body),
            ("b.md", "---\ntitle: projeto atlas\n---\nok\n"),
        ];
        assert!(texts("Projeto Atlas.md", &notes).is_empty());
    }

    #[test]
    fn skips_own_note_and_rejected_notes() {
        let notes = [
            ("Projeto Atlas.md", "projeto atlas"),
            ("a.md", "projeto atlas"),
            ("skip/b.md", "projeto atlas"),
        ];
        let (found, _) = run(
            "Projeto Atlas.md",
            &notes,
            |p| !p.as_str().starts_with("skip"),
            50,
        );
        let paths: Vec<_> = found.found.iter().map(|m| m.path.to_string()).collect();
        assert_eq!(paths, ["a.md"]);
    }

    #[test]
    fn aliases_match() {
        let notes = [
            ("Atlas.md", "---\naliases: [Mapa]\n---\n"),
            ("a.md", "o mapa e o Atlas"),
        ];
        assert_eq!(texts("Atlas.md", &notes), ["mapa", "Atlas"]);
    }

    #[test]
    fn limit_sets_more() {
        let notes = [
            ATLAS,
            ("a.md", "projeto atlas, projeto atlas, projeto atlas"),
        ];
        let (found, _) = run("Projeto Atlas.md", &notes, |_| true, 2);
        assert_eq!((found.found.len(), found.more), (2, true));
        let (found, _) = run("Projeto Atlas.md", &notes, |_| true, 3);
        assert_eq!((found.found.len(), found.more), (3, false));
    }

    #[test]
    fn offsets_point_into_the_original() {
        let content = "---\nx: 1\n---\nÀ ordem\r\nvia AÇÃO aqui\n";
        let notes = [("Ação.md", ""), ("a.md", content)];
        let (found, _) = run("Ação.md", &notes, |_| true, 50);
        let m = &found.found[0];
        assert_eq!(&content[m.range.clone()], m.text);
        assert_eq!(
            (m.text.as_str(), m.line, m.context.as_str()),
            ("AÇÃO", 5, "via AÇÃO aqui")
        );
    }
}
