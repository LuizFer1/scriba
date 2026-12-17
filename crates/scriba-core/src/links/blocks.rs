//! Trechos de uma nota: títulos, seções, blocos e frontmatter.

use std::collections::HashSet;
use std::ops::Range;

use super::rename::TextEdit;
use crate::tasks::new_id;

/// O `^id` no fim da linha, pela regra do Obsidian: `^` seguido só de A-Z, a-z,
/// 0-9 e hífen, precedido de espaço, tab ou do começo.
pub fn block_id(body: &str) -> Option<std::ops::Range<usize>> {
    let trimmed = body.trim_end();
    let at = trimmed.rfind('^')?;
    let name = &trimmed[at + 1..];
    let spaced = trimmed[..at].is_empty() || trimmed[..at].ends_with([' ', '\t']);
    let valid = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    (spaced && valid).then_some(at..trimmed.len())
}

/// Texto de um título sem os `#`.
pub fn heading(line: &str) -> Option<(usize, &str)> {
    let text = line.trim_start_matches(' ');
    let level = text.len() - text.trim_start_matches('#').len();
    let rest = &text[level..];
    ((1..=6).contains(&level) && rest.starts_with([' ', '\t']))
        .then(|| (level, rest.trim().trim_end_matches('#').trim_end()))
}

/// Linha que abre ou fecha um bloco de código cercado.
pub(super) fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

/// Onde fica o trecho `fragment` em `content`: do título até o próximo do mesmo
/// nível, ou o bloco marcado com `^bloco`.
pub fn section(content: &str, fragment: &str) -> Option<std::ops::Range<usize>> {
    // `[[nota#A#B]]` aponta para o último.
    let last = fragment.rsplit('#').next().unwrap_or(fragment);
    if let Some(id) = last.strip_prefix('^') {
        return block_range(content, id);
    }
    let wanted = last.to_lowercase();
    let mut at = 0;
    let mut found: Option<(usize, usize)> = None;
    let mut fenced = false;
    for line in content.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let text = line.trim_end_matches(['\n', '\r']);
        if is_fence(text) {
            fenced = !fenced;
        }
        if fenced {
            continue;
        }
        let Some((level, title)) = heading(text) else {
            continue;
        };
        match found {
            None if title.to_lowercase() == wanted => found = Some((start, level)),
            Some((from, depth)) if level <= depth => return Some(from..start),
            _ => {}
        }
    }
    found.map(|(from, _)| from..content.len())
}

/// O corpo da nota, sem o frontmatter.
pub fn without_frontmatter(content: &str) -> &str {
    let mut lines = content.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return content;
    }
    let mut at = content.find('\n').map_or(content.len(), |end| end + 1);
    for line in lines {
        at += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return &content[at..];
        }
    }
    content
}

/// Um parágrafo ou item de lista, para escolher o destino de um `^`.
pub struct BlockInfo {
    pub id: Option<String>,
    pub range: Range<usize>,
    /// Onde o `^id` entra: o fim da linha do item, ou da última do parágrafo.
    pub id_at: usize,
    pub text: String,
}

/// Linha de tabela ou citação: estrutura que `blocks()` não lista.
fn structured(text: &str) -> bool {
    text.trim_start().starts_with(['>', '|'])
}

struct Line<'a> {
    start: usize,
    end: usize,
    text: &'a str,
    code: bool,
}

impl Line<'_> {
    fn blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    fn indent(&self) -> usize {
        self.text.len() - self.text.trim_start().len()
    }

    /// Linha que não continua um parágrafo.
    fn breaks_paragraph(&self) -> bool {
        self.code || self.blank() || heading(self.text).is_some() || self.marker().is_some()
    }

    /// Tamanho do marcador de item (`- `, `1. `), se a linha abre um item.
    fn marker(&self) -> Option<usize> {
        let text = self.text.trim_start();
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        let sign = if digits > 0 { digits + 1 } else { 1 };
        let marked = match text.as_bytes().get(digits) {
            Some(b'.' | b')') => digits > 0,
            Some(b'-' | b'*' | b'+') => digits == 0,
            _ => false,
        };
        (marked && text[sign..].starts_with([' ', '\t'])).then_some(sign + 1)
    }
}

/// As linhas da nota, marcando as de código cercado e do frontmatter.
fn lines(content: &str) -> Vec<Line<'_>> {
    let body_at = content.len() - without_frontmatter(content).len();
    let mut fenced = false;
    let mut at = 0;
    let mut out = Vec::new();
    for raw in content.split_inclusive('\n') {
        let text = raw.trim_end_matches(['\n', '\r']);
        let fence = is_fence(text);
        fenced ^= fence;
        out.push(Line {
            start: at,
            end: at + text.len(),
            text,
            code: fence || fenced || at < body_at,
        });
        at += raw.len();
    }
    out
}

/// Última linha de um item: as continuações e os filhos mais recuados.
fn item_end(lines: &[Line], first: usize) -> usize {
    let base = lines[first].indent();
    let mut last = first;
    for (at, line) in lines.iter().enumerate().skip(first + 1) {
        if line.code || (!line.blank() && line.indent() <= base) {
            break;
        }
        if !line.blank() {
            last = at;
        }
    }
    last
}

/// Primeira e última linha do parágrafo que contém a linha `at`.
fn paragraph(lines: &[Line], at: usize) -> (usize, usize) {
    let mut first = at;
    while first > 0 && !lines[first - 1].breaks_paragraph() {
        first -= 1;
    }
    let mut last = at;
    while last + 1 < lines.len() && !lines[last + 1].breaks_paragraph() {
        last += 1;
    }
    (first, last)
}

/// O bloco estruturado que termina antes da linha vazia que precede `at`.
fn structure_before(lines: &[Line], at: usize) -> Option<(usize, usize)> {
    let last = (0..at).rev().find(|&i| !lines[i].blank())?;
    if lines[last].code || !lines[at - 1].blank() {
        return None;
    }
    let first = (0..=last).rev().find(|&i| i == 0 || lines[i - 1].blank())?;
    Some((first, last))
}

fn id_matches(text: &str, id: &str) -> bool {
    block_id(text).is_some_and(|at| text[at.start + 1..at.end].eq_ignore_ascii_case(id))
}

/// O bloco marcado com `^id`: o parágrafo ou o item inteiro, ou, com o id numa
/// linha própria depois de uma linha vazia, a estrutura anterior (tabela,
/// citação, callout ou lista).
pub fn block_range(content: &str, id: &str) -> Option<Range<usize>> {
    block_id(&format!("^{id}"))?;
    let lines = lines(content);
    let at = lines
        .iter()
        .position(|l| !l.code && id_matches(l.text, id))?;
    let line = &lines[at];
    let alone =
        line.text.trim_start().starts_with('^') && block_id(line.text)?.start == line.indent();
    let (first, last) = if alone && at > 0 && lines[at - 1].blank() {
        structure_before(&lines, at)?
    } else if line.marker().is_some() {
        (at, item_end(&lines, at))
    } else {
        paragraph(&lines, at)
    };
    Some(lines[first].start..lines[last].end)
}

fn block_info(
    lines: &[Line],
    first: usize,
    last: usize,
    id_line: usize,
    marker: usize,
) -> BlockInfo {
    let text = &lines[first].text.trim_start()[marker..];
    let text = block_id(text).map_or(text, |at| &text[..at.start]);
    let id = block_id(lines[id_line].text)
        .map(|at| lines[id_line].text[at.start + 1..at.end].to_string());
    BlockInfo {
        id,
        range: lines[first].start..lines[last].end,
        id_at: lines[id_line].end,
        text: text.trim().chars().take(80).collect(),
    }
}

/// Parágrafos e itens de lista fora de código e frontmatter.
pub fn blocks(content: &str) -> Vec<BlockInfo> {
    let lines = lines(content);
    let mut out = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = &lines[at];
        if line.code || line.blank() || heading(line.text).is_some() {
            at += 1;
        } else if let Some(marker) = line.marker() {
            out.push(block_info(&lines, at, item_end(&lines, at), at, marker));
            at += 1;
        } else {
            let (_, last) = paragraph(&lines, at);
            let prev = &lines[at.saturating_sub(1)];
            let continued = at > 0 && !prev.blank() && !prev.code && heading(prev.text).is_none();
            if !continued && !structured(line.text) {
                out.push(block_info(&lines, at, last, last, 0));
            }
            at = last + 1;
        }
    }
    out
}

/// Dá um `^id` novo ao bloco: no fim da última linha de um parágrafo ou item,
/// ou, numa estrutura (tabela, citação), em linha própria depois de uma vazia.
/// Devolve a edição e o id, ou `None` se o bloco já tem id.
pub fn add_block_id(content: &str, block: &BlockInfo) -> Option<(TextEdit, String)> {
    let id = fresh_block_id(&mut taken_ids(content));
    add_block_id_with(content, block, &id).map(|edit| (edit, id))
}

/// Os ids de bloco já usados em `content`, em minúsculas.
pub fn taken_ids(content: &str) -> HashSet<String> {
    blocks(content)
        .into_iter()
        .filter_map(|b| b.id.map(|id| id.to_lowercase()))
        .collect()
}

/// Um id novo fora de `taken`, que passa a contê-lo.
pub fn fresh_block_id(taken: &mut HashSet<String>) -> String {
    let id = new_id(taken);
    taken.insert(id.to_lowercase());
    id
}

/// Como `add_block_id`, mas com o `id` dado (para repetir um id já mostrado).
pub fn add_block_id_with(content: &str, block: &BlockInfo, id: &str) -> Option<TextEdit> {
    if block.id.is_some() {
        return None;
    }
    let first = content.get(block.range.clone())?;
    let rest = &content[block.range.end..];
    let eol = if rest.starts_with("\r\n") || (rest.is_empty() && content.contains("\r\n")) {
        "\r\n"
    } else {
        "\n"
    };
    let (at, replacement) = if structured(first) {
        (block.range.end, format!("{eol}{eol}^{id}"))
    } else {
        (block.id_at, format!(" ^{id}"))
    };
    Some(TextEdit {
        range: at..at,
        original: String::new(),
        replacement,
    })
}
