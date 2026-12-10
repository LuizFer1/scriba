//! Comandos de formatação: cada um liga e desliga a marcação em volta da
//! seleção ou das linhas selecionadas. Só texto e seleção, sem interface.

use std::ops::Range;

use scriba_core::preview::{
    self, InlineSpan, LinePrefix, ListMarker, SpanKind, Unit, UnitKind, line_prefix,
};

use super::buffer::{Buffer, Selection};

/// O que a barra de ferramentas ou um atalho pode pedir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Bold,
    Italic,
    Strikethrough,
    Code,
    Link,
    /// Nível de 1 a 6; zero tira o título.
    Heading(u8),
    BulletList,
    NumberedList,
    TaskList,
    Quote,
    CodeBlock,
}

pub fn apply(buffer: &mut Buffer, format: Format) {
    match format {
        Format::Bold => toggle_inline(buffer, SpanKind::Bold, "**"),
        Format::Italic => toggle_inline(buffer, SpanKind::Italic, "*"),
        Format::Strikethrough => toggle_inline(buffer, SpanKind::Strikethrough, "~~"),
        Format::Code => toggle_inline(buffer, SpanKind::Code, "`"),
        Format::Link => toggle_link(buffer),
        Format::Heading(level) => set_heading(buffer, level.min(6)),
        Format::BulletList => toggle_list(buffer, List::Bullet),
        Format::NumberedList => toggle_list(buffer, List::Numbered),
        Format::TaskList => toggle_list(buffer, List::Task),
        Format::Quote => toggle_quote(buffer),
        Format::CodeBlock => toggle_code_block(buffer),
    }
}

fn unit_of(units: &[Unit], at: usize) -> Option<&Unit> {
    units.get(preview::unit_at(units, at))
}

/// Dentro de código e frontmatter a sintaxe do Markdown não vale.
fn literal(unit: Option<&Unit>) -> bool {
    unit.is_some_and(|unit| matches!(unit.kind, UnitKind::Code { .. } | UnitKind::Frontmatter))
}

/// Quantos `#` abrem o título em `rest`, e quantos bytes eles ocupam.
fn hashes(rest: &str) -> (u8, usize) {
    let after = rest.trim_start_matches('#');
    let count = rest.len() - after.len();
    if !(1..=6).contains(&count) || !(after.is_empty() || after.starts_with([' ', '\t'])) {
        return (0, 0);
    }
    let len = rest.len() - after.trim_start_matches([' ', '\t']).len();
    (count as u8, len)
}

/// Uma linha, seus marcadores e onde o texto começa.
struct Line {
    range: Range<usize>,
    prefix: LinePrefix,
    level: u8,
    /// Começo do texto, em bytes da linha.
    content: usize,
}

fn line(text: &str, range: Range<usize>) -> Line {
    let line = &text[range.clone()];
    let prefix = line_prefix(line);
    let (level, len) = hashes(&line[prefix.len..]);
    Line {
        content: prefix.len + len,
        range,
        prefix,
        level,
    }
}

/// O trecho do cursor que um par de marcadores envolveria: a palavra.
fn word(text: &str, at: usize) -> Range<usize> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let start = text[..at].trim_end_matches(part).len();
    let end = text.len() - text[at..].trim_start_matches(part).len();
    let found = &text[start..end];
    let start = start + found.len() - found.trim_start_matches('_').len();
    let end = end - (found.len() - found.trim_end_matches('_').len());
    start.min(at)..end.max(at)
}

/// Um par recém-inserido, ainda vazio, em volta do cursor: apaga.
fn remove_empty_pair(buffer: &mut Buffer, delimiter: &str) -> bool {
    let caret = buffer.selection().head;
    let text = buffer.text();
    let mark = delimiter.as_bytes()[0] as char;
    let before = caret - text[..caret].trim_end_matches(mark).len();
    let after = text[caret..].len() - text[caret..].trim_start_matches(mark).len();
    let found = |count: usize| match mark {
        // Um número par de asteriscos é negrito, não itálico.
        '*' if delimiter.len() == 1 => count % 2 == 1,
        _ => count >= delimiter.len(),
    };
    if !found(before) || !found(after) {
        return false;
    }
    // Encostado em letra ou número, é texto do usuário: o par inserido por um
    // comando nunca nasce assim.
    if text[..caret - before].ends_with(char::is_alphanumeric)
        || text[caret + after..].starts_with(char::is_alphanumeric)
    {
        return false;
    }
    let len = delimiter.len();
    let edits = [(caret - len..caret + len, String::new())];
    buffer.apply_edits_selecting(&edits, Selection::caret(caret - len));
    true
}

/// Estende o trecho sobre o que ele corta ao meio.
fn widen(mut range: Range<usize>, spans: &[InlineSpan], kind: SpanKind) -> Range<usize> {
    loop {
        let before = range.clone();
        for span in spans {
            let overlaps = span.range.start < range.end && range.start < span.range.end;
            // Aninhado é caber no conteúdo do outro, ou contê-lo inteiro.
            let nested = span.content.start <= range.start && range.end <= span.content.end
                || range.start <= span.range.start && span.range.end <= range.end;
            // Um código é indivisível para as outras marcações.
            if overlaps && (span.kind == kind || span.kind == SpanKind::Code || !nested) {
                range.start = range.start.min(span.range.start);
                range.end = range.end.max(span.range.end);
            }
        }
        if range == before {
            return range;
        }
    }
}

/// O texto de `range` sem os marcadores de `kind`, já com o par novo em volta.
/// Devolve também quanto do começo é marcador e o tamanho do conteúdo.
fn wrapped(
    text: &str,
    range: Range<usize>,
    spans: &[InlineSpan],
    kind: SpanKind,
    delimiter: &str,
) -> (String, usize, usize) {
    let mut markers: Vec<Range<usize>> = spans
        .iter()
        .filter(|span| {
            span.kind == kind && range.start <= span.range.start && span.range.end <= range.end
        })
        .flat_map(|span| {
            [
                span.range.start..span.content.start,
                span.content.end..span.range.end,
            ]
        })
        .collect();
    markers.sort_by_key(|marker| marker.start);
    let mut content = String::new();
    let mut at = range.start;
    for marker in markers {
        if marker.start >= at {
            content.push_str(&text[at..marker.start]);
        }
        at = at.max(marker.end);
    }
    content.push_str(&text[at..range.end]);

    let (open, close) = if kind == SpanKind::Code && content.contains('`') {
        ("`` ".to_owned(), " ``".to_owned())
    } else {
        (delimiter.to_owned(), delimiter.to_owned())
    };
    let (skip, len) = (open.len(), content.len());
    (format!("{open}{content}{close}"), skip, len)
}

fn unwrap_edits<'a>(spans: impl Iterator<Item = &'a InlineSpan>) -> Vec<(Range<usize>, String)> {
    let mut edits: Vec<_> = spans
        .flat_map(|span| {
            [
                (span.range.start..span.content.start, String::new()),
                (span.content.end..span.range.end, String::new()),
            ]
        })
        .collect();
    edits.sort_by_key(|(range, _)| range.start);
    edits.dedup_by(|a, b| a.0 == b.0);
    edits
}

fn toggle_inline(buffer: &mut Buffer, kind: SpanKind, delimiter: &str) {
    let selection = buffer.selection();
    let selected = selection.range();
    if selected.is_empty() && remove_empty_pair(buffer, delimiter) {
        return;
    }
    let text = buffer.text();
    let units = preview::units(text);
    let spans = preview::inline_spans(text);

    if selected.is_empty() {
        let caret = selection.head;
        if literal(unit_of(&units, caret)) {
            return;
        }
        let inside = spans
            .iter()
            .filter(|span| span.kind == kind && span.range.start < caret && caret < span.range.end)
            .min_by_key(|span| span.range.len());
        if let Some(span) = inside {
            let edits = unwrap_edits(std::iter::once(span));
            buffer.apply_edits(&edits);
            return;
        }
        let target = widen(word(text, caret), &spans, kind);
        let relative = caret.saturating_sub(target.start);
        let (new, skip, _) = wrapped(text, target.clone(), &spans, kind, delimiter);
        let after = Selection::caret(target.start + skip + relative);
        buffer.apply_edits_selecting(&[(target, new)], after);
        return;
    }

    // Cada linha ganha o seu par, sem os espaços das pontas.
    let mut parts = Vec::new();
    for start in buffer.selected_lines() {
        if literal(unit_of(&units, start)) {
            continue;
        }
        let line = line(text, buffer.line_at(start));
        let from = selected.start.max(line.range.start + line.content);
        let to = selected.end.min(line.range.end);
        if from >= to {
            continue;
        }
        let piece = &text[from..to];
        let from = from + piece.len() - piece.trim_start().len();
        let to = from + piece.trim().len();
        if from < to {
            parts.push(from..to);
        }
    }
    if parts.is_empty() {
        return;
    }
    let covering = |part: &Range<usize>| {
        spans.iter().find(|span| {
            span.kind == kind && span.range.start <= part.start && part.end <= span.range.end
        })
    };
    if parts.iter().all(|part| covering(part).is_some()) {
        let edits = unwrap_edits(parts.iter().filter_map(covering));
        buffer.apply_edits(&edits);
        return;
    }

    // Estendidos, trechos de linhas diferentes podem se encontrar.
    let mut widened: Vec<Range<usize>> = Vec::with_capacity(parts.len());
    for part in parts {
        let mut part = widen(part, &spans, kind);
        while let Some(previous) = widened.pop_if(|previous| previous.end > part.start) {
            part = previous.start.min(part.start)..previous.end.max(part.end);
        }
        widened.push(part);
    }
    let mut edits = Vec::new();
    let (mut first, mut last) = (None, 0);
    let mut grown = 0isize;
    for part in widened {
        let (new, skip, len) = wrapped(text, part.clone(), &spans, kind, delimiter);
        let start = part.start.saturating_add_signed(grown) + skip;
        first.get_or_insert(start);
        last = start + len;
        grown += new.len() as isize - part.len() as isize;
        edits.push((part, new));
    }
    let first = first.unwrap_or(last);
    let after = if selection.anchor <= selection.head {
        Selection {
            anchor: first,
            head: last,
        }
    } else {
        Selection {
            anchor: last,
            head: first,
        }
    };
    buffer.apply_edits_selecting(&edits, after);
}

fn toggle_link(buffer: &mut Buffer) {
    let selected = buffer.selection().range();
    let text = buffer.text();
    if literal(unit_of(&preview::units(text), selected.start)) {
        return;
    }
    let spans = preview::inline_spans(text);
    let inside = spans.iter().find(|span| {
        matches!(span.kind, SpanKind::Link | SpanKind::WikiLink)
            && span.range.start <= selected.start
            && selected.end <= span.range.end
            && (!selected.is_empty()
                || span.range.start < selected.start && selected.start < span.range.end)
    });
    if let Some(span) = inside {
        // Um wikilink já é um link; não há o que embrulhar nele.
        if span.kind == SpanKind::Link {
            let content = text[span.content.clone()].to_owned();
            let after = Selection {
                anchor: span.range.start,
                head: span.range.start + content.len(),
            };
            buffer.apply_edits_selecting(&[(span.range.clone(), content)], after);
        }
        return;
    }
    let target = if selected.is_empty() {
        word(text, selected.start)
    } else {
        selected
    };
    let label = &text[target.clone()];
    if label.contains('\n') {
        return;
    }
    // Sem texto, o cursor começa nele; com texto, no endereço.
    let caret = match label.len() {
        0 => target.start + 1,
        len => target.start + len + 3,
    };
    let new = format!("[{label}]()");
    buffer.apply_edits_selecting(&[(target, new)], Selection::caret(caret));
}

/// As linhas que um comando de bloco muda. Linhas em branco só contam quando
/// são a única.
fn target_lines(buffer: &Buffer, units: &[Unit]) -> Vec<Line> {
    let starts = buffer.selected_lines();
    let single = starts.len() == 1;
    starts
        .into_iter()
        .filter(|&start| {
            !unit_of(units, start).is_some_and(|unit| {
                matches!(
                    unit.kind,
                    UnitKind::Code { .. } | UnitKind::Frontmatter | UnitKind::Table
                )
            })
        })
        .map(|start| line(buffer.text(), buffer.line_at(start)))
        .filter(|line| {
            single
                || !buffer.text()[line.range.start + line.prefix.quote_len..line.range.end]
                    .trim()
                    .is_empty()
        })
        .collect()
}

/// Troca `from..to` da linha por `new`, se mudar alguma coisa.
fn replace_in_line(
    edits: &mut Vec<(Range<usize>, String)>,
    text: &str,
    line: &Line,
    from: usize,
    to: usize,
    new: String,
) {
    let range = line.range.start + from..line.range.start + to;
    if text[range.clone()] != new {
        edits.push((range, new));
    }
}

/// O título sublinhado (`===` ou `---`) que contém a linha: o começo dele e o
/// trecho do sublinhado, com a quebra anterior.
fn underlined(buffer: &Buffer, units: &[Unit], at: usize) -> Option<(usize, Range<usize>)> {
    let unit = unit_of(units, at).filter(|unit| matches!(unit.kind, UnitKind::Heading(_)))?;
    let body = unit.body(buffer.text());
    if line(buffer.text(), buffer.line_at(body.start)).level != 0 {
        return None;
    }
    let under = buffer.line_at(body.end);
    if under.start == body.start {
        return None;
    }
    let before = buffer.line_at(buffer.clip(under.start - 1));
    Some((body.start, before.end..under.end))
}

fn set_heading(buffer: &mut Buffer, level: u8) {
    let text = buffer.text();
    let units = preview::units(text);
    let lines = target_lines(buffer, &units);
    let level_of = |at: usize, line: &Line| match underlined(buffer, &units, at) {
        Some(_) => unit_of(&units, at).map_or(0, |unit| match unit.kind {
            UnitKind::Heading(level) => level,
            _ => 0,
        }),
        None => line.level,
    };
    // Pedir o nível que já existe tira o título.
    let level = if lines
        .iter()
        .all(|line| level_of(line.range.start, line) == level)
    {
        0
    } else {
        level
    };
    let prefix = match level {
        0 => String::new(),
        level => format!("{} ", "#".repeat(usize::from(level))),
    };
    let mut edits = Vec::new();
    let mut done = Vec::new();
    for target in &lines {
        if let Some((start, under)) = underlined(buffer, &units, target.range.start) {
            if !done.contains(&start) {
                done.push(start);
                let first = line(text, buffer.line_at(start));
                let from = first.prefix.quote_len;
                replace_in_line(
                    &mut edits,
                    text,
                    &first,
                    from,
                    first.content,
                    prefix.clone(),
                );
                edits.push((under, String::new()));
            }
        } else if level != 0 || target.level != 0 {
            let from = target.prefix.quote_len;
            replace_in_line(
                &mut edits,
                text,
                target,
                from,
                target.content,
                prefix.clone(),
            );
        }
    }
    buffer.apply_edits(&edits);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Bullet,
    Numbered,
    Task,
}

fn listed(line: &Line) -> Option<List> {
    line.prefix.marker.as_ref().map(|marker| match marker {
        ListMarker::Bullet => List::Bullet,
        ListMarker::Ordered(_) => List::Numbered,
        ListMarker::Task { .. } => List::Task,
    })
}

fn toggle_list(buffer: &mut Buffer, list: List) {
    let text = buffer.text();
    let lines = target_lines(buffer, &preview::units(text));
    let remove = lines.iter().all(|line| listed(line) == Some(list));
    // Número seguinte por nível de recuo.
    let mut counters: Vec<(usize, u32)> = Vec::new();
    let mut edits = Vec::new();
    for line in &lines {
        let from = line.prefix.quote_len + line.prefix.indent;
        let indent = line.prefix.indent;
        counters.retain(|&(level, _)| level <= indent);
        let number = match counters.last_mut() {
            Some((level, count)) if *level == indent => {
                *count += 1;
                *count
            }
            _ => {
                counters.push((indent, 1));
                1
            }
        };
        let marker = match list {
            _ if remove => String::new(),
            // Uma tarefa já feita continua feita.
            List::Task if listed(line) == Some(List::Task) => continue,
            List::Task => "- [ ] ".to_owned(),
            List::Bullet => "- ".to_owned(),
            List::Numbered => format!("{number}. "),
        };
        replace_in_line(&mut edits, text, line, from, line.content, marker);
    }
    buffer.apply_edits(&edits);
}

fn toggle_quote(buffer: &mut Buffer) {
    let text = buffer.text();
    let units = preview::units(text);
    let lines: Vec<_> = buffer
        .selected_lines()
        .into_iter()
        .filter(|&start| {
            !unit_of(&units, start).is_some_and(|unit| unit.kind == UnitKind::Frontmatter)
        })
        .map(|start| line(text, buffer.line_at(start)))
        .collect();
    let remove = lines.iter().all(|line| line.prefix.quote_depth > 0);
    let mut edits = Vec::new();
    for line in &lines {
        let from = line.range.start;
        if !remove {
            edits.push((from..from, "> ".to_owned()));
        } else if let Some(at) = text[line.range.clone()].find('>') {
            let len = if text[from + at + 1..line.range.end].starts_with(' ') {
                2
            } else {
                1
            };
            edits.push((from + at..from + at + len, String::new()));
        }
    }
    buffer.apply_edits(&edits);
}

/// A cerca que abre ou fecha um bloco de código na linha.
fn fence(buffer: &Buffer, range: Range<usize>) -> Option<(char, usize)> {
    let line = &buffer.text()[range];
    let rest = line[line_prefix(line).quote_len..].trim_start_matches([' ', '\t']);
    let mark = rest.chars().next().filter(|&c| c == '`' || c == '~')?;
    let len = rest.len() - rest.trim_start_matches(mark).len();
    (len >= 3).then_some((mark, len))
}

fn toggle_code_block(buffer: &mut Buffer) {
    let selection = buffer.selection();
    let starts = buffer.selected_lines();
    let Some(&start) = starts.first() else {
        return;
    };
    let units = preview::units(buffer.text());
    match unit_of(&units, start) {
        Some(unit) if matches!(unit.kind, UnitKind::Code { .. }) => {
            let body = unit.body(buffer.text());
            unfence(buffer, body);
        }
        Some(unit) if unit.kind == UnitKind::Frontmatter => {}
        _ => {
            let first = buffer.line_at(start);
            let last = buffer.line_at(starts.last().copied().unwrap_or(start));
            let text = &buffer.text()[first.start..last.end];
            let quote = &text[..line_prefix(&buffer.text()[first.clone()]).quote_len];
            // A cerca precisa ser maior que qualquer sequência lá dentro.
            let ticks = text
                .split(|c| c != '`')
                .map(str::len)
                .max()
                .map_or(3, |longest| (longest + 1).max(3));
            let mark = "`".repeat(ticks);
            let eol = buffer.eol();
            let open = format!("{quote}{mark}{eol}");
            let new = format!("{open}{text}{eol}{quote}{mark}");
            let moved = |at: usize| at + open.len();
            let after = Selection {
                anchor: moved(selection.anchor),
                head: moved(selection.head),
            };
            buffer.apply_edits_selecting(&[(first.start..last.end, new)], after);
        }
    }
}

/// Tira as cercas, ou o recuo, do bloco de código em `body`.
fn unfence(buffer: &mut Buffer, body: Range<usize>) {
    let first = buffer.line_at(body.start);
    let Some((mark, len)) = fence(buffer, first.clone()) else {
        // Bloco recuado: quatro espaços ou uma tabulação a menos.
        let mut edits = Vec::new();
        let mut at = Some(body.start);
        while let Some(start) = at.filter(|&start| start <= body.end) {
            let line = &buffer.text()[buffer.line_at(start)];
            let quote = line_prefix(line).quote_len;
            let rest = &line[quote..];
            let indent = if rest.starts_with('\t') {
                1
            } else {
                rest.len() - rest.trim_start_matches(' ').len()
            };
            if indent > 0 {
                let from = start + quote;
                edits.push((from..from + indent.min(4), String::new()));
            }
            at = buffer.text()[start..].find('\n').map(|i| start + i + 1);
        }
        buffer.apply_edits(&edits);
        return;
    };
    let text = buffer.text();
    let last = buffer.line_at(body.end);
    let closed = last.start > first.start
        && fence(buffer, last.clone()).is_some_and(|(other, count)| other == mark && count >= len);
    // Começo e fim do que está entre as cercas.
    let from = text[first.end..]
        .find('\n')
        .map_or(text.len(), |at| first.end + at + 1);
    let to = if closed {
        buffer.line_at(buffer.clip(last.start - 1)).end
    } else {
        body.end
    };
    let (from, to) = (from.min(body.end), to.min(body.end));
    let inner = text[from..to.max(from)].to_owned();
    let moved = |at: usize| {
        if at <= body.start {
            at
        } else if at > body.end {
            at - (body.len() - inner.len())
        } else {
            body.start + at.saturating_sub(from).min(inner.len())
        }
    };
    let selection = buffer.selection();
    let after = Selection {
        anchor: moved(selection.anchor),
        head: moved(selection.head),
    };
    buffer.apply_edits_selecting(&[(body, inner)], after);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `|` é o cursor; `«` e `»` marcam o começo e o fim de uma seleção.
    fn buffer(marked: &str) -> Buffer {
        let mut text = String::new();
        let (mut anchor, mut head) = (0, 0);
        for c in marked.chars() {
            match c {
                '|' => (anchor, head) = (text.len(), text.len()),
                '«' => anchor = text.len(),
                '»' => head = text.len(),
                _ => text.push(c),
            }
        }
        let mut buffer = Buffer::new(text);
        buffer.set_selection(anchor, head);
        buffer
    }

    fn marked(buffer: &Buffer) -> String {
        let mut text = buffer.text().to_owned();
        let selection = buffer.selection();
        if selection.anchor == selection.head {
            text.insert(selection.head, '|');
        } else {
            let range = selection.range();
            text.insert(range.end, '»');
            text.insert(range.start, '«');
        }
        text
    }

    fn run(from: &str, format: Format) -> String {
        let mut buffer = buffer(from);
        apply(&mut buffer, format);
        marked(&buffer)
    }

    /// Aplica e confere o resultado; um único desfazer volta ao começo.
    #[track_caller]
    fn check(from: &str, format: Format, to: &str) {
        let mut buffer = buffer(from);
        let original = buffer.text().to_owned();
        apply(&mut buffer, format);
        assert_eq!(marked(&buffer), to, "{format:?} em {from:?}");
        if buffer.text() != original {
            assert!(buffer.undo());
            assert_eq!(buffer.text(), original, "um passo de desfazer");
        }
    }

    #[test]
    fn bold_wraps_the_selection_and_toggles_off() {
        check("um «dois» três", Format::Bold, "um **«dois»** três");
        check("um **«dois»** três", Format::Bold, "um «dois» três");
        check("um **do|is** três", Format::Bold, "um do|is três");
        check("um «**dois**» três", Format::Bold, "um «dois» três");
        check("um __do|is__", Format::Bold, "um do|is");
    }

    #[test]
    fn a_caret_wraps_the_word_or_opens_an_empty_pair() {
        check("um do|is três", Format::Bold, "um **do|is** três");
        check("um dois|", Format::Italic, "um *dois|*");
        check("um |", Format::Bold, "um **|**");
        check("um **|**", Format::Bold, "um |");
        check("um **|**", Format::Italic, "um ***|***");
        check("um ***|***", Format::Italic, "um **|**");
        check("~~|~~", Format::Strikethrough, "|");
        check("`|`", Format::Code, "|");
    }

    #[test]
    fn italic_and_bold_nest_without_eating_each_other() {
        check("**x|**", Format::Italic, "***x|***");
        check("***x|***", Format::Italic, "**x|**");
        check("***x|***", Format::Bold, "*x|*");
        check("**_x|_**", Format::Italic, "**x|**");
        check("*__x|__*", Format::Italic, "__x|__");
        check("# **Tí|tulo**", Format::Bold, "# Tí|tulo");
        check("* *it|em*", Format::Italic, "* it|em");
    }

    #[test]
    fn strikethrough_and_code() {
        check("«a b»", Format::Strikethrough, "~~«a b»~~");
        check("~~a| b~~", Format::Strikethrough, "a| b");
        check("«let x»", Format::Code, "`«let x»`");
        check("`le|t`", Format::Code, "le|t");
        check("«a ` b»", Format::Code, "`` «a ` b» ``");
        check("`` a ` |b ``", Format::Code, "a ` |b");
    }

    #[test]
    fn spaces_stay_outside_and_each_line_gets_its_own_pair() {
        check("a« bb »c", Format::Bold, "a **«bb»** c");
        check("«- um\n- dois»", Format::Bold, "- **«um**\n- **dois»**");
        check("- **«um**\n- **dois»**", Format::Bold, "- «um\n- dois»");
        check("«um\r\n\r\ndois»", Format::Italic, "*«um*\r\n\r\n*dois»*");
        // Parte já em negrito: o resultado é um par só.
        check("«a **b** c»", Format::Bold, "**«a b c»**");
        check("**he«llo** wor»ld", Format::Bold, "**«hello wor»**ld");
    }

    #[test]
    fn a_selection_cutting_through_formatting_takes_it_whole() {
        check("«a **b»c** d", Format::Italic, "*«a **bc**»* d");
        check("[x «y](z) w»", Format::Bold, "**«[x y](z) w»**");
        // Um negrito que passa de uma linha vira um par só.
        check(
            "«**a
b** c»",
            Format::Bold,
            "**«a
b c»**",
        );
    }

    #[test]
    fn escapes_and_literal_asterisks_survive() {
        check(r"**\#a|**", Format::Bold, r"\#a|");
        check(r"*\*a|*", Format::Italic, r"\*a|");
        check(r"~~\~a|~~", Format::Strikethrough, r"\~a|");
        check("~a| b~", Format::Strikethrough, "a| b");
        check(r"[\*a|](u)", Format::Link, r"«\*a»");
        // Asteriscos entre letras não são um par recém-inserido.
        check("2*|*3", Format::Italic, "2**|**3");
    }

    #[test]
    fn code_and_frontmatter_are_left_alone() {
        check("```\nle|t\n```", Format::Bold, "```\nle|t\n```");
        check("---\na: |b\n---\n", Format::Italic, "---\na: |b\n---\n");
        check("```\nle|t\n```", Format::BulletList, "```\nle|t\n```");
    }

    #[test]
    fn links_wrap_the_text_and_unwrap_again() {
        check("ver «aqui»", Format::Link, "ver [aqui](|)");
        check("ver aq|ui", Format::Link, "ver [aqui](|)");
        check("ver |", Format::Link, "ver [|]()");
        check("ver [aq|ui](x.md)", Format::Link, "ver «aqui»");
        check("ver [[no|ta]]", Format::Link, "ver [[no|ta]]");
    }

    #[test]
    fn headings_change_level_and_toggle_off() {
        check("Tí|tulo", Format::Heading(2), "## Tí|tulo");
        check("## Tí|tulo", Format::Heading(3), "### Tí|tulo");
        check("## Tí|tulo", Format::Heading(2), "Tí|tulo");
        check("## Tí|tulo", Format::Heading(0), "Tí|tulo");
        check("- it|em", Format::Heading(1), "# it|em");
        check("> ci|ta", Format::Heading(1), "> # ci|ta");
        check("Tí|tulo\n===\n", Format::Heading(0), "Tí|tulo\n");
        check("Tí|tulo\n---\n", Format::Heading(3), "### Tí|tulo\n");
        check("|", Format::Heading(1), "# |");
    }

    #[test]
    fn lists_replace_each_other_and_toggle_off() {
        check("«um\ndois»", Format::BulletList, "- «um\n- dois»");
        check("- «um\n- dois»", Format::BulletList, "«um\ndois»");
        check("- «um\n- dois»", Format::NumberedList, "1. «um\n2. dois»");
        check(
            "1. «um\n2. dois»",
            Format::TaskList,
            "- [ ] «um\n- [ ] dois»",
        );
        check("- [x] fe|ito", Format::TaskList, "fe|ito");
        check("- [x] fe|ito", Format::BulletList, "- fe|ito");
        // Linhas em branco não ganham marcador; os filhos numeram à parte.
        check(
            "«- a\n\n\t- b\n\t- c\n- d»",
            Format::NumberedList,
            "«1. a\n\n\t1. b\n\t2. c\n2. d»",
        );
        check("|", Format::TaskList, "- [ ] |");
        check("> um|", Format::BulletList, "> - um|");
        check("## Tí|tulo", Format::BulletList, "- Tí|tulo");
    }

    #[test]
    fn quote_adds_and_removes_one_level() {
        check("«um\n\ndois»", Format::Quote, "> «um\n> \n> dois»");
        check("> «um\n> \n> dois»", Format::Quote, "«um\n\ndois»");
        check("> > fun|do", Format::Quote, "> fun|do");
        check("- it|em", Format::Quote, "> - it|em");
    }

    #[test]
    fn code_block_fences_the_lines_and_unfences() {
        check("a\n«b\nc»\nd", Format::CodeBlock, "a\n```\n«b\nc»\n```\nd");
        check("a\n```rust\nb|\n```\nd", Format::CodeBlock, "a\nb|\nd");
        check("~~~\nb|\n~~~", Format::CodeBlock, "b|");
        check("```\nsem| fim", Format::CodeBlock, "sem| fim");
        check("    re|cuo", Format::CodeBlock, "re|cuo");
        check("|", Format::CodeBlock, "```\n|\n```");
        check("a\r\nb|", Format::CodeBlock, "a\r\n```\r\nb|\r\n```");
        check("> co|de", Format::CodeBlock, "> ```\n> co|de\n> ```");
        check("> ```\n> co|de\n> ```", Format::CodeBlock, "> co|de");
        // Uma cerca dentro da seleção pede uma cerca mais longa.
        assert_eq!(
            run("«a\n~~~\n```\nb»", Format::CodeBlock),
            "````\n«a\n~~~\n```\nb»\n````"
        );
    }
}
