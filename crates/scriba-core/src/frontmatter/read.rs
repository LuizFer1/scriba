//! Leitura: localiza o bloco, as chaves e interpreta os valores.

use super::Value;

/// Linhas do documento com o bloco localizado: `1..close` é o interior.
pub(super) struct Document<'a> {
    pub(super) lines: Vec<&'a str>,
    pub(super) close: usize,
}

/// Linhas de uma chave: `lines[start..end]`.
pub(super) struct Entry<'a> {
    pub(super) start: usize,
    pub(super) end: usize,
    /// A chave como escrita, com aspas se houver.
    pub(super) token: &'a str,
    pub(super) inline: &'a str,
    /// Comentário no fim da linha da chave, com o espaço que o precede.
    pub(super) comment: &'a str,
}

pub(super) fn content(line: &str) -> &str {
    line.trim_end_matches(['\r', '\n'])
}

pub(super) fn is_comment_or_blank(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

pub(super) fn is_item(line: &str) -> bool {
    let line = content(line).trim_start();
    line == "-" || line.starts_with("- ")
}

impl<'a> Document<'a> {
    /// `None` sem bloco ou com bloco não fechado.
    pub(super) fn parse(text: &'a str) -> Option<Self> {
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let first = lines.first()?.trim_start_matches('\u{feff}');
        if first.trim_end() != "---" {
            return None;
        }
        let close = 1 + lines[1..]
            .iter()
            .position(|line| matches!(line.trim_end(), "---" | "..."))?;
        Some(Self { lines, close })
    }

    pub(super) fn entry(&self, key: &str) -> Option<Entry<'a>> {
        (1..self.close)
            .filter_map(|index| self.entry_at(index))
            .find(|entry| unquote(entry.token) == key)
    }

    /// A chave escrita na linha `start`, se a linha abre uma.
    pub(super) fn entry_at(&self, start: usize) -> Option<Entry<'a>> {
        let (token, rest) = split_key(content(self.lines[start]))?;
        let (inline, comment) = split_comment(rest);
        let mut end = start + 1;
        let inside = self.lines.iter().enumerate().take(self.close);
        for (index, &line) in inside.skip(start + 1) {
            let indented = line.starts_with([' ', '\t']) && !is_comment_or_blank(line);
            if indented || (inline.is_empty() && !line.starts_with([' ', '\t']) && is_item(line)) {
                end = index + 1;
            } else if !is_comment_or_blank(line) {
                break;
            }
        }
        Some(Entry {
            start,
            end,
            token,
            inline,
            comment,
        })
    }

    pub(super) fn value(&self, entry: &Entry<'_>) -> Option<Value> {
        let rest: Vec<&str> = self.lines[entry.start + 1..entry.end]
            .iter()
            .copied()
            .filter(|line| !is_comment_or_blank(line))
            .collect();
        let inline = entry.inline;
        if inline.is_empty() {
            if rest.is_empty() {
                return None;
            }
            if !rest.iter().all(|line| is_item(line)) {
                return Some(Value::Unsupported);
            }
            let items = rest
                .iter()
                .map(|line| {
                    let item = content(line).trim_start().trim_start_matches('-').trim();
                    scalar(split_comment(item).0).unwrap_or_default()
                })
                .collect();
            return Some(Value::List(items));
        }
        if !rest.is_empty() || inline.starts_with(['|', '>', '{', '&', '*']) {
            return Some(Value::Unsupported);
        }
        if let Some(list) = inline.strip_prefix('[') {
            return Some(match list.strip_suffix(']') {
                Some(inner) => Value::List(split_list(inner)),
                None => Value::Unsupported,
            });
        }
        scalar(inline).map(Value::Scalar)
    }
}

/// `chave: resto` na coluna zero.
fn split_key(line: &str) -> Option<(&str, &str)> {
    if line.starts_with([' ', '\t', '#', '-']) {
        return None;
    }
    let colon = match line.chars().next()? {
        quote @ ('"' | '\'') => 2 + line[1..].find(quote)?,
        _ => line
            .match_indices(':')
            .map(|(index, _)| index)
            .find(|&index| matches!(line[index + 1..].chars().next(), None | Some(' ' | '\t')))?,
    };
    let rest = line.get(colon..)?.strip_prefix(':')?;
    Some((line[..colon].trim_end(), rest))
}

/// Posições, fora de aspas, em que um caractere pode ter significado. Aspas só
/// abrem no começo de um item.
fn outside_quotes(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let flow = text.trim_start().starts_with('[');
    let mut quote = None;
    let mut escaped = false;
    let mut item_start = true;
    text.char_indices().filter(move |&(_, c)| {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if open == '"' && c == '\\' {
                escaped = true;
            } else if c == open {
                quote = None;
            }
            return false;
        }
        if item_start && (c == '"' || c == '\'') {
            quote = Some(c);
            item_start = false;
            return false;
        }
        if !c.is_whitespace() {
            item_start = flow && matches!(c, '[' | ',');
        }
        true
    })
}

/// Separa o valor do comentário (`#` no começo ou depois de espaço).
pub(super) fn split_comment(rest: &str) -> (&str, &str) {
    let value = rest.trim_start();
    let offset = rest.len() - value.len();
    let hash = outside_quotes(value)
        .find(|&(index, c)| c == '#' && (index == 0 || value[..index].ends_with([' ', '\t'])));
    match hash {
        None => (value.trim_end(), ""),
        Some((index, _)) => {
            let head = value[..index].trim_end();
            // o comentário leva junto os espaços que o separam do valor
            // sem valor, o espaço depois de `:` pertence ao comentário
            let from = if head.is_empty() {
                0
            } else {
                offset + head.len()
            };
            (head, rest[from..].trim_end())
        }
    }
}

pub(super) fn split_list(inner: &str) -> Vec<String> {
    if inner.trim().is_empty() {
        return Vec::new();
    }
    let bracketed = format!("[{inner}");
    let mut items = Vec::new();
    let mut start = 1;
    for (index, c) in outside_quotes(&bracketed) {
        if c == ',' {
            items.push(&bracketed[start..index]);
            start = index + 1;
        }
    }
    items.push(&bracketed[start..]);
    // vírgula sobrando no fim não é item
    if items.last().is_some_and(|item| item.trim().is_empty()) {
        items.pop();
    }
    items
        .into_iter()
        .map(|item| scalar(item.trim()).unwrap_or_default())
        .collect()
}

pub(super) fn unquote(token: &str) -> String {
    scalar(token).unwrap_or_else(|| token.to_owned())
}

/// `None` para os nulos do YAML.
pub(super) fn scalar(text: &str) -> Option<String> {
    if text.len() >= 2 && text.starts_with('\'') && text.ends_with('\'') {
        return Some(text[1..text.len() - 1].replace("''", "'"));
    }
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        let mut out = String::new();
        let mut chars = text[1..text.len() - 1].chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other @ ('"' | '\\' | '/')) => out.push(other),
                Some(other) => out.extend(['\\', other]),
                None => out.push('\\'),
            }
        }
        return Some(out);
    }
    (!is_null(text)).then(|| text.to_owned())
}

pub(super) fn is_null(text: &str) -> bool {
    matches!(text, "" | "~" | "null" | "Null" | "NULL")
}
