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

/// Depois de um item `n` entrar (`added`) ou sair da lista na linha do cursor:
/// renumera os irmãos de baixo que seguiam a contagem a partir de `n + 1`. Uma
/// lista numerada de outro jeito (todos `1.`, por exemplo) fica como está.
fn renumber(buffer: &mut Buffer, indent: usize, quote: u8, n: u64, added: bool) {
    let mut expected = n.saturating_add(1);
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
            renumber(buffer, indent, quote, n, false);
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
            renumber(buffer, indent, quote, n, true);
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
        renumber(buffer, item.indent, item.quote, n, false);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Monta o buffer a partir de um texto com `|` no lugar do cursor.
    fn buffer(marked: &str) -> Buffer {
        let at = marked.find('|').expect("cursor");
        let mut buffer = Buffer::new(marked.replacen('|', "", 1));
        buffer.set_selection(at, at);
        buffer
    }

    fn shown(buffer: &Buffer) -> String {
        let mut text = buffer.text().to_owned();
        text.insert(buffer.selection().head, '|');
        text
    }

    fn check(action: impl Fn(&mut Buffer), cases: &[(&str, &str)]) {
        for (before, after) in cases {
            let mut buffer = buffer(before);
            action(&mut buffer);
            assert_eq!(shown(&buffer), *after, "de {before:?}");
            if buffer.undo() {
                assert_eq!(shown(&buffer), *before, "desfazer num passo");
            }
        }
    }

    #[test]
    fn enter_continues_lists_and_quotes() {
        check(
            enter,
            &[
                ("- um|", "- um\n- |"),
                ("* um|\nx", "* um\n* |\nx"),
                ("  + um|", "  + um\n  + |"),
                ("9. um|", "9. um\n10. |"),
                ("1) um|", "1) um\n2) |"),
                ("- [x] feita|", "- [x] feita\n- [ ] |"),
                ("> citação|", "> citação\n> |"),
                ("> > dupla|", "> > dupla\n> > |"),
                ("> - na citação|", "> - na citação\n> - |"),
                ("> um\n> dois|", "> um\n> dois\n> |"),
                ("- um|dois", "- um\n- |dois"),
                ("- um|\r\n- dois\r\n", "- um\r\n- |\r\n- dois\r\n"),
            ],
        );
    }

    #[test]
    fn enter_on_an_empty_item_ends_the_list() {
        check(
            enter,
            &[
                ("- um\n- |", "- um\n|"),
                ("1. um\n2. |", "1. um\n|"),
                ("- [ ] |", "|"),
                ("- um\n\t- |", "- um\n|"),
                ("> um\n> |", "> um\n|"),
                ("> - |", "> |"),
                ("- um\r\n- |\r\nfim", "- um\r\n|\r\nfim"),
            ],
        );
    }

    #[test]
    fn enter_elsewhere_just_breaks_the_line() {
        check(
            enter,
            &[
                ("texto|", "texto\n|"),
                ("|- um", "\n|- um"),
                ("-|um", "-\n|um"),
                ("# título|", "# título\n|"),
                ("a\r\nb|", "a\r\nb\r\n|"),
            ],
        );
    }

    #[test]
    fn backspace_at_the_start_of_an_item_removes_the_marker() {
        let remove = |buffer: &mut Buffer| {
            assert!(remove_marker(buffer));
        };
        check(
            remove,
            &[
                ("- |um", "|um"),
                ("12. |um", "|um"),
                ("- [ ] |um", "|um"),
                ("  - |um", "|um"),
                ("> |um", "|um"),
                ("> > |um", "> |um"),
                ("> - |um", "> |um"),
                ("a\r\n- |um\r\n", "a\r\n|um\r\n"),
            ],
        );
        for other in ["-| um", "- um|", "texto|", "# |título", "|"] {
            let mut buffer = buffer(other);
            assert!(!remove_marker(&mut buffer), "{other:?}");
            assert_eq!(shown(&buffer), other);
        }
    }

    #[test]
    fn ordered_lists_are_renumbered_around_enter() {
        check(
            enter,
            &[
                (
                    "1. a|
2. b
3. c",
                    "1. a
2. |
3. b
4. c",
                ),
                (
                    "1) a|b
2) c",
                    "1) a
2) |b
3) c",
                ),
                (
                    "9. a|
10. b",
                    "9. a
10. |
11. b",
                ),
                // O que está dentro do item e as linhas em branco não contam.
                (
                    "1. a|
   - x
   1. y

2. b",
                    "1. a
2. |
   - x
   1. y

3. b",
                ),
                (
                    "> 1. a|
> 2. b",
                    "> 1. a
> 2. |
> 3. b",
                ),
                // Numerada de outro jeito, fica como está; outra lista também.
                (
                    "1. a|
1. b",
                    "1. a
2. |
1. b",
                ),
                (
                    "1. a|

texto

2. b",
                    "1. a
2. |

texto

2. b",
                ),
                (
                    "1. a
2. |
3. b
4. c",
                    "1. a
|
2. b
3. c",
                ),
            ],
        );
    }

    #[test]
    fn ordered_lists_are_renumbered_when_a_marker_is_removed() {
        let remove = |buffer: &mut Buffer| {
            assert!(remove_marker(buffer));
        };
        check(
            remove,
            &[
                (
                    "1. a
2. |b
3. c
4. d",
                    "1. a
|b
2. c
3. d",
                ),
                (
                    "1. |a
2. b
",
                    "|a
1. b
",
                ),
                (
                    "1. |a
1. b",
                    "|a
1. b",
                ),
            ],
        );
    }

    #[test]
    fn tab_nests_an_item_with_its_children() {
        let tab = |buffer: &mut Buffer| {
            assert!(indent(buffer, None));
        };
        check(
            tab,
            &[
                ("- a\n- b|", "- a\n\t- b|"),
                ("- a\n- |b\n\t- c\n- d", "- a\n\t- |b\n\t\t- c\n- d"),
                ("- a\n\t- x\n- b|", "- a\n\t- x\n\t- b|"),
                ("> - a\n> - b|", "> - a\n> \t- b|"),
                ("- a\r\n- b|\r\n", "- a\r\n\t- b|\r\n"),
                // Sem irmão acima, virar filho daria um bloco de código.
                ("- a|", "- a|"),
                ("texto\n- a|", "texto\n- a|"),
                ("- a\n\t- b|", "- a\n\t- b|"),
            ],
        );
        let mut plain = buffer("texto|");
        assert!(!indent(&mut plain, None));
    }

    #[test]
    fn items_with_children_nest_by_the_indent_unit() {
        let mut item = buffer("- a\n- |b\n  - c");
        assert!(indent(&mut item, Some(2)));
        assert_eq!(item.text(), "- a\n  - b\n    - c");
        assert!(outdent(&mut item, Some(2)));
        assert_eq!(item.text(), "- a\n- b\n  - c");
    }

    #[test]
    fn shift_tab_outdents_an_item_with_its_children() {
        let back = |buffer: &mut Buffer| {
            assert!(outdent(buffer, None));
        };
        check(
            back,
            &[
                ("- a\n\t- b|\n\t\t- c", "- a\n- b|\n\t- c"),
                ("- a\n  - |b", "- a\n- |b"),
                ("> - a\n> \t- b|", "> - a\n> - b|"),
                ("- a|", "- a|"),
            ],
        );
        let mut plain = buffer("\ttexto|");
        assert!(!outdent(&mut plain, None));
    }
}
