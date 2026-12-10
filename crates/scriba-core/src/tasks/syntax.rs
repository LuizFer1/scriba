//! Gramática de uma linha de tarefa: prefixo, checkbox e metadados nos dois
//! formatos. Leitura e escrita usam os mesmos intervalos, então o que não é
//! reconhecido nunca é tocado.

use std::ops::Range;

use jiff::civil::Date;

use super::model::{FieldKey, Fields, Format, OnCompletion, Priority};

pub(crate) struct LineParts<'a> {
    pub quote_depth: usize,
    pub indent: usize,
    pub bullet_at: usize,
    pub status_at: usize,
    pub status: char,
    /// Tudo depois do `]`, sem a quebra de linha.
    pub body: &'a str,
    pub eol: &'a str,
}

pub(crate) fn split_eol(line: &str) -> (&str, &str) {
    let text = line.strip_suffix('\n').unwrap_or(line);
    let text = text.strip_suffix('\r').unwrap_or(text);
    (text, &line[text.len()..])
}

/// Marcadores de citação e recuo: `(profundidade, colunas, posição do texto)`.
pub(crate) fn line_prefix(text: &str) -> (usize, usize, usize) {
    let bytes = text.as_bytes();
    let (mut depth, mut column, mut at) = (0, 0, 0);
    while at < bytes.len() {
        match bytes[at] {
            b' ' => column += 1,
            b'\t' => column += 4 - column % 4,
            b'>' => {
                depth += 1;
                column = 0;
                if bytes.get(at + 1) == Some(&b' ') {
                    at += 1;
                }
            }
            _ => break,
        }
        at += 1;
    }
    (depth, column, at)
}

/// Tamanho do marcador de lista no começo de `text`, sem o espaço seguinte.
pub(crate) fn bullet_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let len = match bytes.first()? {
        b'-' | b'*' | b'+' => 1,
        b'0'..=b'9' => {
            let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            if digits > 9 || !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            digits + 1
        }
        _ => return None,
    };
    matches!(bytes.get(len), None | Some(b' ' | b'\t')).then_some(len)
}

pub(crate) fn split_line(line: &str) -> Option<LineParts<'_>> {
    let (text, eol) = split_eol(line);
    if text.contains(['\n', '\r']) {
        return None;
    }
    let (quote_depth, indent, bullet_at) = line_prefix(text);
    let after_bullet = bullet_at + bullet_len(&text[bullet_at..])?;
    let rest = &text[after_bullet..];
    let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    if spaces == 0 {
        return None;
    }
    let open = after_bullet + spaces;
    let mut chars = text[open..].chars();
    if chars.next()? != '[' {
        return None;
    }
    let status = chars.next()?;
    if matches!(status, '[' | ']' | '\t') || chars.next()? != ']' {
        return None;
    }
    let status_at = open + 1;
    let body_at = status_at + status.len_utf8() + 1;
    let body = &text[body_at..];
    if !(body.is_empty() || body.starts_with([' ', '\t'])) {
        return None;
    }
    Some(LineParts {
        quote_depth,
        indent,
        bullet_at,
        status_at,
        status,
        body,
        eol,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldSyntax {
    Bracket,
    Paren,
    Emoji,
}

#[derive(Debug)]
pub(crate) struct FieldSpan {
    pub range: Range<usize>,
    pub key: FieldKey,
    /// Valor como escrito, sem espaços nas pontas.
    pub value: String,
    pub syntax: FieldSyntax,
}

#[derive(Debug)]
pub(crate) struct Scan {
    /// Em ordem e sem sobreposição.
    pub spans: Vec<FieldSpan>,
    /// Intervalo do `^id` no fim da linha.
    pub block_id: Option<Range<usize>>,
}

pub(crate) fn scan(body: &str) -> Scan {
    let code = code_spans(body);
    let mut spans: Vec<FieldSpan> = Vec::new();
    let mut at = 0;
    while let Some(c) = body[at..].chars().next() {
        if let Some(range) = code.iter().find(|r| r.contains(&at)) {
            at = range.end;
            continue;
        }
        let found = match c {
            '[' | '(' => inline_field(body, at),
            _ => emoji_field(body, at),
        };
        match found {
            Some(span) => {
                at = span.range.end;
                spans.push(span);
            }
            None => at += c.len_utf8(),
        }
    }
    drop_inner_priorities(body, &mut spans);
    let block_id = block_id(body).filter(|r| !spans.iter().any(|s| s.range.end > r.start));
    Scan { spans, block_id }
}

fn code_spans(body: &str) -> Vec<Range<usize>> {
    let bytes = body.as_bytes();
    let run = |at: usize| bytes[at..].iter().take_while(|&&b| b == b'`').count();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'`' {
            at += 1;
            continue;
        }
        let ticks = run(at);
        let mut close = at + ticks;
        let end = loop {
            if close >= bytes.len() {
                break None;
            }
            let n = run(close);
            if n == ticks {
                break Some(close + n);
            }
            close += n.max(1);
        };
        match end {
            Some(end) => {
                spans.push(at..end);
                at = end;
            }
            None => at += ticks,
        }
    }
    spans
}

/// `[chave:: valor]` ou `(chave:: valor)` começando em `at`.
fn inline_field(body: &str, at: usize) -> Option<FieldSpan> {
    // `[[…]]` é wikilink e `\[` é colchete literal.
    if body[..at].ends_with(['[', '\\']) {
        return None;
    }
    let open = body.as_bytes()[at];
    let (close, syntax) = if open == b'[' {
        (b']', FieldSyntax::Bracket)
    } else {
        (b')', FieldSyntax::Paren)
    };
    let (name, after) = body[at + 1..].split_once("::")?;
    let name = name.trim();
    let key = FieldKey::ALL
        .into_iter()
        .find(|k| k.name().eq_ignore_ascii_case(name))?;
    let value_at = body.len() - after.len();
    let mut depth = 0usize;
    for (i, &b) in after.as_bytes().iter().enumerate() {
        if b == open {
            depth += 1;
        } else if b == close {
            if depth == 0 {
                return Some(FieldSpan {
                    range: at..value_at + i + 1,
                    key,
                    value: after[..i].trim().to_owned(),
                    syntax,
                });
            }
            depth -= 1;
        }
    }
    None
}

fn signifier(c: char) -> Option<(FieldKey, Option<Priority>)> {
    use FieldKey as K;
    let key = match c {
        '\u{1F4C5}' | '\u{1F4C6}' | '\u{1F5D3}' => K::Due,
        '\u{23F3}' | '\u{231B}' => K::Scheduled,
        '\u{1F6EB}' => K::Start,
        '\u{2795}' => K::Created,
        '\u{2705}' => K::Completion,
        '\u{274C}' => K::Cancelled,
        '\u{1F501}' => K::Repeat,
        '\u{1F194}' => K::Id,
        '\u{26D4}' => K::DependsOn,
        '\u{1F3C1}' => K::OnCompletion,
        '\u{1F53A}' => return Some((K::Priority, Some(Priority::Highest))),
        '\u{23EB}' => return Some((K::Priority, Some(Priority::High))),
        '\u{1F53C}' => return Some((K::Priority, Some(Priority::Medium))),
        '\u{1F53D}' => return Some((K::Priority, Some(Priority::Low))),
        '\u{23EC}' => return Some((K::Priority, Some(Priority::Lowest))),
        _ => return None,
    };
    Some((key, None))
}

fn id_len(text: &str) -> usize {
    text.bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        .count()
}

/// Quantos bytes de `text` formam o valor do campo; zero se não houver valor,
/// caso em que o emoji é só texto.
fn emoji_value_len(key: FieldKey, text: &str) -> usize {
    match key {
        FieldKey::Repeat => {
            let len = text
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b','))
                .count();
            text[..len].trim_end().len()
        }
        FieldKey::Id => id_len(text),
        FieldKey::DependsOn => {
            let mut len = id_len(text);
            while len > 0 {
                let Some(next) = text[len..].trim_start().strip_prefix(',') else {
                    break;
                };
                let next = next.trim_start();
                match id_len(next) {
                    0 => break,
                    n => len = text.len() - next.len() + n,
                }
            }
            len
        }
        FieldKey::OnCompletion => {
            let len = id_len(text);
            match OnCompletion::from_name(&text[..len]) {
                Some(_) => len,
                None => 0,
            }
        }
        _ => {
            // Só o formato `0000-00-00`; a validade da data é vista depois.
            let shaped = text.len() >= 10
                && text.bytes().take(10).enumerate().all(|(i, b)| match i {
                    4 | 7 => b == b'-',
                    _ => b.is_ascii_digit(),
                });
            if shaped { 10 } else { 0 }
        }
    }
}

fn emoji_field(body: &str, at: usize) -> Option<FieldSpan> {
    let c = body[at..].chars().next()?;
    let (key, priority) = signifier(c)?;
    let mut end = at + c.len_utf8();
    // Seletor de variação que muitos teclados acrescentam.
    if body[end..].starts_with('\u{FE0F}') {
        end += '\u{FE0F}'.len_utf8();
    }
    let value = match priority {
        Some(p) => p.name().to_owned(),
        None => {
            let rest = &body[end..];
            let start = body.len() - rest.trim_start_matches([' ', '\t']).len();
            let len = emoji_value_len(key, &body[start..]);
            if len == 0 {
                return None;
            }
            end = start + len;
            body[start..end].to_owned()
        }
    };
    Some(FieldSpan {
        range: at..end,
        key,
        value,
        syntax: FieldSyntax::Emoji,
    })
}

/// Como no Obsidian Tasks, o emoji de prioridade só vale perto do fim: se logo
/// depois dele (fora tags e block-id) vem texto comum, faz parte da descrição.
fn drop_inner_priorities(body: &str, spans: &mut Vec<FieldSpan>) {
    let mut i = spans.len();
    while i > 0 {
        i -= 1;
        if spans[i].key != FieldKey::Priority || spans[i].syntax != FieldSyntax::Emoji {
            continue;
        }
        let end = spans[i].range.end;
        let next = spans.get(i + 1).map_or(body.len(), |s| s.range.start);
        let mut rest = body[end..next].trim_start();
        while rest.starts_with(['#', '^']) {
            let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
            rest = rest[word..].trim_start();
        }
        // Um campo inline desconhecido também é metadado.
        let unknown_field = rest.starts_with(['[', '(']) && rest.contains("::");
        if !rest.is_empty() && !unknown_field {
            spans.remove(i);
        }
    }
}

fn block_id(body: &str) -> Option<Range<usize>> {
    let trimmed = body.trim_end();
    let at = trimmed.rfind('^')?;
    let name = &trimmed[at + 1..];
    let spaced = trimmed[..at].is_empty() || trimmed[..at].ends_with([' ', '\t']);
    let valid = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    (spaced && valid).then_some(at..trimmed.len())
}

pub(crate) fn parse_date(text: &str) -> Option<Date> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let number = |range: Range<usize>| -> Option<i16> {
        let part = text.get(range)?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    Date::new(
        number(0..4)?,
        number(5..7)?.try_into().ok()?,
        number(8..10)?.try_into().ok()?,
    )
    .ok()
}

pub(crate) fn split_ids(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn fields_of(scan: &Scan) -> Fields {
    let mut fields = Fields::default();
    for span in &scan.spans {
        let value = span.value.as_str();
        if value.is_empty() {
            continue;
        }
        let ok = match span.key {
            FieldKey::Due => fill(&mut fields.due, parse_date(value)),
            FieldKey::Scheduled => fill(&mut fields.scheduled, parse_date(value)),
            FieldKey::Start => fill(&mut fields.start, parse_date(value)),
            FieldKey::Created => fill(&mut fields.created, parse_date(value)),
            FieldKey::Completion => fill(&mut fields.completion, parse_date(value)),
            FieldKey::Cancelled => fill(&mut fields.cancelled, parse_date(value)),
            FieldKey::Repeat => fill(&mut fields.repeat, Some(value.to_owned())),
            FieldKey::Priority => fill(&mut fields.priority, Priority::from_name(value)),
            FieldKey::Id => fill(&mut fields.id, Some(value.to_owned())),
            FieldKey::OnCompletion => {
                fill(&mut fields.on_completion, OnCompletion::from_name(value))
            }
            FieldKey::DependsOn => {
                for id in split_ids(value) {
                    if !fields.depends_on.contains(&id) {
                        fields.depends_on.push(id);
                    }
                }
                true
            }
        };
        if !ok {
            fields.invalid.push((span.key, value.to_owned()));
        }
    }
    fields
}

/// Preenche o campo se ainda vazio. Devolve se o valor foi entendido.
fn fill<T>(slot: &mut Option<T>, value: Option<T>) -> bool {
    let understood = value.is_some();
    if slot.is_none() {
        *slot = value;
    }
    understood
}

pub(crate) fn format_of(scan: &Scan) -> Format {
    let emoji = scan.spans.iter().any(|s| s.syntax == FieldSyntax::Emoji);
    let dataview = scan.spans.iter().any(|s| s.syntax != FieldSyntax::Emoji);
    match (emoji, dataview) {
        (false, false) => Format::Plain,
        (false, true) => Format::Dataview,
        (true, false) => Format::Emoji,
        (true, true) => Format::Mixed,
    }
}

/// Corpo sem os metadados e sem o block-id.
pub(crate) fn description_of(body: &str, scan: &Scan) -> String {
    let mut parts = Vec::new();
    let mut at = 0;
    let holes = scan
        .spans
        .iter()
        .map(|s| s.range.clone())
        .chain(scan.block_id.clone())
        .chain(std::iter::once(body.len()..body.len()));
    for hole in holes {
        let part = body[at..hole.start].trim();
        if !part.is_empty() {
            parts.push(part);
        }
        at = hole.end;
    }
    parts.join(" ")
}

/// Tags como o Obsidian as entende: `#` depois de espaço, com ao menos um
/// caractere que não seja dígito.
pub(crate) fn tags_of(description: &str) -> Vec<String> {
    let code = code_spans(description);
    let mut tags: Vec<String> = Vec::new();
    for (at, _) in description.match_indices('#') {
        let before = description[..at].chars().next_back();
        if before.is_some_and(|c| !c.is_whitespace()) || code.iter().any(|r| r.contains(&at)) {
            continue;
        }
        let rest = &description[at + 1..];
        let end = rest
            .find(|c: char| {
                // Inclui acentos combinantes (texto em NFD).
                !(c.is_alphanumeric() || matches!(c, '_' | '-' | '/' | '\u{0300}'..='\u{036F}'))
            })
            .unwrap_or(rest.len());
        let tag = &rest[..end];
        if tag.chars().any(|c| !c.is_ascii_digit()) && !tags.iter().any(|t| t == tag) {
            tags.push(tag.to_owned());
        }
    }
    tags
}
