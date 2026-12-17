//! Edição de listas e citações: continuar com Enter, tirar o marcador com
//! Backspace e mudar o nível com Tab. Só texto e seleção, sem interface.

use std::ops::Range;

use scriba_core::preview::{LinePrefix, ListMarker, line_prefix};

use super::buffer::{Buffer, EditKind};
use super::indent;

/// A linha que contém `at` e os marcadores dela.
fn line(buffer: &Buffer, at: usize) -> (Range<usize>, LinePrefix) {
    let range = buffer.line_at(at);
    let prefix = line_prefix(&buffer.text()[range.clone()]);
    (range, prefix)
}

/// O marcador que o item seguinte recebe, escrito como o atual.
fn next_marker(written: &str, marker: &ListMarker) -> String {
    match marker {
        ListMarker::Bullet => written.to_owned(),
        // A caixa do novo item começa desmarcada.
        ListMarker::Task { .. } => match written.find('[') {
            Some(open) if written.len() > open + 2 => {
                format!("{} {}", &written[..=open], &written[open + 2..])
            }
            _ => written.to_owned(),
        },
        ListMarker::Ordered(_) => {
            let digits = written.len()
                - written
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .len();
            let number = written[..digits].parse::<u64>().unwrap_or(0);
            format!("{}{}", number.saturating_add(1), &written[digits..])
        }
    }
}

/// O número de um item ordenado.
fn number(prefix: &LinePrefix) -> Option<u64> {
    match &prefix.marker {
        Some(ListMarker::Ordered(marker)) => marker[..marker.len() - 1].parse().ok(),
        _ => None,
    }
}

/// Depois de um item entrar (`added`) ou sair da lista na linha do cursor:
/// renumera os irmãos de baixo que seguiam a contagem a partir de `first`. Uma
/// lista numerada de outro jeito (todos `1.`, por exemplo) fica como está.
fn renumber(buffer: &mut Buffer, indent: usize, quote: u8, first: u64, added: bool) {
    let mut expected = first;
    let mut current = buffer.line_at(buffer.selection().head);
    while let Some(next) = next_line(buffer, &current) {
        current = next.clone();
        let item = level(buffer, next.clone());
        if item.quote != quote {
            break;
        }
        // Linhas em branco e o que está dentro do item não contam.
        if item.blank || item.indent > indent {
            continue;
        }
        let prefix = line_prefix(&buffer.text()[next.clone()]);
        if item.indent < indent || number(&prefix) != Some(expected) {
            break;
        }
        let start = next.start + prefix.quote_len + prefix.indent;
        let digits = buffer.text()[start..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        let new = if added {
            expected.saturating_add(1)
        } else {
            expected - 1
        };
        buffer.replace_after_selection(start..start + digits, &new.to_string());
        current = buffer.line_at(next.start);
        expected = expected.saturating_add(1);
    }
}

/// Enter: continua a lista ou citação; num item vazio, encerra.
pub fn enter(buffer: &mut Buffer) {
    buffer.begin_group();
    if !buffer.selection().range().is_empty() {
        buffer.insert("", EditKind::Other);
    }
    let head = buffer.selection().head;
    let (range, prefix) = line(buffer, head);
    let text = &buffer.text()[range.clone()];
    let listed = prefix.marker.is_some() || prefix.quote_len > 0;
    let eol = buffer.eol();
    let ordered = number(&prefix);
    let (quote, indent) = (
        prefix.quote_depth,
        columns(&text[prefix.quote_len..prefix.quote_len + prefix.indent]),
    );
    if !listed || head - range.start < prefix.len {
        buffer.insert(eol, EditKind::Typing);
    } else if text[prefix.len..].trim().is_empty() {
        // Item vazio: sai da lista, mas continua dentro da citação.
        let kept = if prefix.marker.is_some() {
            text[..prefix.quote_len].to_owned()
        } else {
            String::new()
        };
        buffer.replace(range, &kept, EditKind::Other);
        if let Some(n) = ordered {
            renumber(buffer, indent, quote, n.saturating_add(1), false);
        }
    } else {
        let before = prefix.quote_len + prefix.indent;
        let continuation = match &prefix.marker {
            Some(marker) => format!(
                "{}{}",
                &text[..before],
                next_marker(&text[before..prefix.len], marker)
            ),
            None => text[..prefix.len].to_owned(),
        };
        buffer.insert(&format!("{eol}{continuation}"), EditKind::Other);
        if let Some(n) = ordered {
            renumber(buffer, indent, quote, n.saturating_add(1), true);
        }
    }
    buffer.end_group();
}

/// Backspace no começo do conteúdo de um item: tira o marcador. Devolve
/// `false` quando não é esse o caso.
pub fn remove_marker(buffer: &mut Buffer) -> bool {
    if !buffer.selection().range().is_empty() {
        return false;
    }
    let head = buffer.selection().head;
    let (range, prefix) = line(buffer, head);
    if prefix.len == 0 || head - range.start != prefix.len {
        return false;
    }
    let start = if prefix.marker.is_some() {
        prefix.quote_len
    } else if let Some(quote) = buffer.text()[range.start..head].rfind('>') {
        // Citação: sai um nível por vez.
        quote
    } else {
        return false;
    };
    let item = number(&prefix).map(|n| (n, level(buffer, range.clone())));
    buffer.begin_group();
    buffer.replace(range.start + start..head, "", EditKind::Other);
    if let Some((n, item)) = item {
        renumber(buffer, item.indent, item.quote, n.saturating_add(1), false);
    }
    buffer.end_group();
    true
}

/// Largura em colunas do recuo, com tabulação de quatro em quatro.
fn columns(text: &str) -> usize {
    text.chars().fold(0, |column, c| match c {
        '\t' => column + 4 - column % 4,
        _ => column + 1,
    })
}

/// Citação, recuo e marcador de uma linha em colunas.
struct Level {
    quote: u8,
    indent: usize,
    listed: bool,
    blank: bool,
}

fn level(buffer: &Buffer, range: Range<usize>) -> Level {
    let text = &buffer.text()[range];
    let prefix = line_prefix(text);
    Level {
        quote: prefix.quote_depth,
        indent: columns(&text[prefix.quote_len..prefix.quote_len + prefix.indent]),
        listed: prefix.marker.is_some(),
        blank: text[prefix.quote_len..].trim().is_empty(),
    }
}

fn next_line(buffer: &Buffer, range: &Range<usize>) -> Option<Range<usize>> {
    let at = buffer.text()[range.end..].find('\n')?;
    Some(buffer.line_at(range.end + at + 1))
}

/// Há um irmão acima, do qual o item pode virar filho.
fn has_sibling_above(buffer: &Buffer, range: &Range<usize>, item: &Level) -> bool {
    let mut start = range.start;
    while let Some(previous) = start.checked_sub(1) {
        let previous = buffer.line_at(buffer.clip(previous));
        start = previous.start;
        let level = level(buffer, previous);
        if level.quote != item.quote {
            return false;
        }
        if level.blank || level.indent > item.indent {
            continue;
        }
        return level.listed && level.indent == item.indent;
    }
    false
}

/// Os começos das linhas a recuar: as selecionadas e os filhos da última.
fn item_lines(buffer: &Buffer) -> Option<Vec<usize>> {
    let mut starts = buffer.selected_lines();
    if !starts
        .iter()
        .any(|&start| level(buffer, buffer.line_at(start)).listed)
    {
        return None;
    }
    let mut last = buffer.line_at(*starts.last()?);
    let parent = level(buffer, last.clone());
    while let Some(next) = next_line(buffer, &last) {
        let child = level(buffer, next.clone());
        if !parent.listed
            || child.blank
            || child.quote != parent.quote
            || child.indent <= parent.indent
        {
            break;
        }
        starts.push(next.start);
        last = next;
    }
    Some(starts)
}

/// Tab num item de lista. Devolve `false` fora de uma lista.
pub fn indent(buffer: &mut Buffer, spaces: Option<usize>) -> bool {
    let Some(starts) = item_lines(buffer) else {
        return false;
    };
    if !buffer.text()[buffer.selection().range()].contains('\n') {
        let range = buffer.line_at(starts[0]);
        let item = level(buffer, range.clone());
        if !has_sibling_above(buffer, &range, &item) {
            return true;
        }
    }
    let unit = indent::unit(spaces);
    let edits: Vec<_> = starts
        .iter()
        .map(|&start| {
            let at = start + line(buffer, start).1.quote_len;
            (at..at, unit.clone())
        })
        .collect();
    buffer.apply_edits(&edits);
    true
}

/// Shift+Tab num item de lista. Devolve `false` fora de uma lista.
pub fn outdent(buffer: &mut Buffer, spaces: Option<usize>) -> bool {
    let Some(starts) = item_lines(buffer) else {
        return false;
    };
    let edits: Vec<_> = starts
        .iter()
        .filter_map(|&start| {
            let (range, prefix) = line(buffer, start);
            let at = start + prefix.quote_len;
            let rest = &buffer.text()[at..range.end];
            let length = indent::removable(rest, spaces);
            (length > 0).then(|| (at..at + length, String::new()))
        })
        .collect();
    if !edits.is_empty() {
        buffer.apply_edits(&edits);
    }
    true
}

/// O item que começa na linha `first`, com os filhos: da linha ao fim da última.
fn block(buffer: &Buffer, first: Range<usize>) -> Range<usize> {
    let parent = level(buffer, first.clone());
    let mut last = first.clone();
    while let Some(next) = next_line(buffer, &last) {
        let child = level(buffer, next.clone());
        if child.blank || child.quote != parent.quote || child.indent <= parent.indent {
            break;
        }
        last = next;
    }
    first.start..last.end
}

/// O irmão do item, colado nele na lista: sem linha em branco no meio.
fn sibling(buffer: &Buffer, item: &Range<usize>, first: &Level, up: bool) -> Option<Range<usize>> {
    let ours = |level: &Level| level.quote == first.quote && !level.blank;
    if !up {
        let next = next_line(buffer, &buffer.line_at(item.end))?;
        let found = level(buffer, next.clone());
        let same = ours(&found) && found.listed && found.indent == first.indent;
        return same.then(|| block(buffer, next));
    }
    let mut start = item.start;
    while let Some(previous) = start.checked_sub(1) {
        let previous = buffer.line_at(buffer.clip(previous));
        start = previous.start;
        let found = level(buffer, previous.clone());
        if !ours(&found) {
            return None;
        }
        if found.indent == first.indent {
            return found.listed.then(|| block(buffer, previous));
        }
        if found.indent < first.indent {
            return None;
        }
    }
    None
}

/// `text`, um item numerado, com o número trocado por `n`.
fn with_number(text: &str, n: u64) -> String {
    let prefix = line_prefix(text);
    let start = prefix.quote_len + prefix.indent;
    let digits = text[start..].bytes().take_while(u8::is_ascii_digit).count();
    format!("{}{n}{}", &text[..start], &text[start + digits..])
}

/// O recuo cru da linha de `at`, depois da citação.
fn indent_of(buffer: &Buffer, at: usize) -> String {
    let (range, prefix) = line(buffer, at);
    let start = range.start + prefix.quote_len;
    buffer.text()[start..start + prefix.indent].to_owned()
}

/// A linha com o recuo `old` trocado por `new`; sem `old`, como está.
fn reindent(text: &str, old: &str, new: &str) -> String {
    let quote = line_prefix(text).quote_len;
    match text[quote..].strip_prefix(old) {
        Some(rest) => format!("{}{new}{rest}", &text[..quote]),
        None => text.to_owned(),
    }
}

mod moving;
pub use moving::{move_item, move_item_to};

#[cfg(test)]
#[path = "blocks_tests.rs"]
mod tests;
