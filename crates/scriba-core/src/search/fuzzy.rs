//! Busca aproximada de nomes de arquivo para o quick switcher.

use std::ops::Range;

use crate::vault::VaultPath;

use super::fold::{Folded, fold};

const WORD_START: i32 = 16;
const CONSECUTIVE: i32 = 12;
const GAP: i32 = -6;
const NAME_BONUS: i32 = 50;
const EXACT_BONUS: i32 = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMatch {
    pub path: VaultPath,
    pub score: i32,
    /// Intervalos, em bytes de `path`, das letras encontradas.
    pub matches: Vec<Range<usize>>,
}

/// Pontuação e letras encontradas de uma busca em um texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextMatch {
    pub score: i32,
    /// Intervalos, em bytes do texto, das letras encontradas.
    pub matches: Vec<Range<usize>>,
}

/// Casa `query` (sem maiúsculas, acentos nem espaços) com `text`; busca vazia
/// casa com tudo, sem destaques.
pub fn match_text(query: &str, text: &str) -> Option<TextMatch> {
    align(&fold_query(query), text)
}

fn fold_query(query: &str) -> Vec<char> {
    fold(query).chars().filter(|c| !c.is_whitespace()).collect()
}

/// Melhor alinhamento de `query` como subsequência de `candidate`.
fn align(query: &[char], candidate: &str) -> Option<TextMatch> {
    if query.is_empty() {
        return Some(TextMatch {
            score: 0,
            matches: Vec::new(),
        });
    }
    // Descarta cedo quem não contém a subsequência.
    let folded = Folded::new(candidate);
    let mut rest = folded.text.chars();
    if !query.iter().all(|&q| rest.any(|c| c == q)) {
        return None;
    }
    let text: Vec<(usize, char)> = folded.text.char_indices().collect();
    let bonus = |j: usize| {
        let starts = j == 0 || " _-./(".contains(text[j - 1].1);
        if starts { WORD_START } else { 0 }
    };

    // `scores[j]`: melhor pontuação com a letra atual da busca na posição `j`;
    // `back[i][j]`: posição da letra anterior nesse alinhamento.
    let mut scores: Vec<Option<i32>> = text
        .iter()
        .enumerate()
        .map(|(j, &(_, c))| (c == query[0]).then(|| bonus(j) - j.min(8) as i32))
        .collect();
    let mut back = vec![vec![0; text.len()]; query.len()];
    for (i, &q) in query.iter().enumerate().skip(1) {
        let mut next = vec![None; text.len()];
        // Melhor posição anterior com ao menos uma letra pulada.
        let mut gapped: Option<(i32, usize)> = None;
        for j in 1..text.len() {
            if j >= 2
                && let Some(score) = scores[j - 2]
                && gapped.is_none_or(|(best, _)| score > best)
            {
                gapped = Some((score, j - 2));
            }
            if text[j].1 != q {
                continue;
            }
            let near = scores[j - 1].map(|s| (s + CONSECUTIVE, j - 1));
            let far = gapped.map(|(s, k)| (s + GAP, k));
            if let Some((score, k)) = near.into_iter().chain(far).max_by_key(|&(s, _)| s) {
                next[j] = Some(score + bonus(j));
                back[i][j] = k;
            }
        }
        scores = next;
    }

    let (mut j, score) = scores
        .iter()
        .enumerate()
        .filter_map(|(j, s)| s.map(|s| (j, s)))
        .max_by_key(|&(j, s)| (s, std::cmp::Reverse(j)))?;
    let mut positions = vec![j];
    for i in (1..query.len()).rev() {
        j = back[i][j];
        positions.push(j);
    }

    let mut matches: Vec<Range<usize>> = Vec::new();
    for &j in positions.iter().rev() {
        let (at, c) = text[j];
        let range = folded.source_range(at, at + c.len_utf8());
        match matches.last_mut() {
            Some(last) if last.end >= range.start => last.end = last.end.max(range.end),
            _ => matches.push(range),
        }
    }
    // Entre nomes igualmente bons, o mais curto.
    Some(TextMatch {
        score: score - (text.len() / 4) as i32,
        matches,
    })
}

fn match_path(query: &[char], path: &VaultPath) -> Option<FileMatch> {
    let name = if path.is_note() {
        path.stem()
    } else {
        path.name()
    };
    let TextMatch { score, matches } = match align(query, name) {
        Some(TextMatch { score, mut matches }) => {
            // O nome é o fim do caminho.
            let offset = path.as_str().len() - path.name().len();
            for range in &mut matches {
                *range = range.start + offset..range.end + offset;
            }
            let exact = fold(path.stem()).chars().eq(query.iter().copied());
            let bonus = NAME_BONUS + if exact { EXACT_BONUS } else { 0 };
            TextMatch {
                score: score + bonus,
                matches,
            }
        }
        None => align(query, path.as_str())?,
    };
    Some(FileMatch {
        path: path.clone(),
        score,
        matches,
    })
}

/// Os `limit` melhores arquivos para `query`. Primeiro pelo nome, depois pelo
/// caminho inteiro (`pasta/nota`); espaços na busca são ignorados.
pub fn match_files<'a>(
    query: &str,
    files: impl IntoIterator<Item = &'a VaultPath>,
    limit: usize,
) -> Vec<FileMatch> {
    let query = fold_query(query);
    let mut found: Vec<FileMatch> = files
        .into_iter()
        .filter_map(|path| match_path(&query, path))
        .collect();
    found.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    found.truncate(limit);
    found
}
