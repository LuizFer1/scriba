//! Leitura e escrita tolerantes do frontmatter, só para o subconjunto que o
//! Scriba usa: `chave: valor`, textos entre aspas, listas `[a, b]` e listas em
//! bloco `- item`.
//!
//! A escrita troca apenas as linhas da chave alterada: chaves desconhecidas,
//! comentários, ordem, quebras de linha, BOM e corpo ficam byte a byte.

/// Valor de uma chave do topo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Scalar(String),
    List(Vec<String>),
    /// Mapa aninhado, bloco `|`/`>`, âncora ou texto em várias linhas.
    Unsupported,
}

/// Linhas do documento com o bloco localizado: `1..close` é o interior.
struct Document<'a> {
    lines: Vec<&'a str>,
    close: usize,
}

/// Linhas de uma chave: `lines[start..end]`.
struct Entry<'a> {
    start: usize,
    end: usize,
    /// A chave como escrita, com aspas se houver.
    token: &'a str,
    inline: &'a str,
    /// Comentário no fim da linha da chave, com o espaço que o precede.
    comment: &'a str,
}

fn content(line: &str) -> &str {
    line.trim_end_matches(['\r', '\n'])
}

fn is_comment_or_blank(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

fn is_item(line: &str) -> bool {
    let line = content(line).trim_start();
    line == "-" || line.starts_with("- ")
}

impl<'a> Document<'a> {
    /// `None` sem bloco ou com bloco não fechado.
    fn parse(text: &'a str) -> Option<Self> {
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

    fn entry(&self, key: &str) -> Option<Entry<'a>> {
        (1..self.close)
            .filter_map(|index| self.entry_at(index))
            .find(|entry| unquote(entry.token) == key)
    }

    /// A chave escrita na linha `start`, se a linha abre uma.
    fn entry_at(&self, start: usize) -> Option<Entry<'a>> {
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

    fn value(&self, entry: &Entry<'_>) -> Option<Value> {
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
fn split_comment(rest: &str) -> (&str, &str) {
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

fn split_list(inner: &str) -> Vec<String> {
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

fn unquote(token: &str) -> String {
    scalar(token).unwrap_or_else(|| token.to_owned())
}

/// `None` para os nulos do YAML.
fn scalar(text: &str) -> Option<String> {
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

fn is_null(text: &str) -> bool {
    matches!(text, "" | "~" | "null" | "Null" | "NULL")
}

fn needs_quotes(value: &str, in_list: bool) -> bool {
    is_null(value)
        || value.trim() != value
        || value.contains(['\n', '\r', '\t'])
        || value.starts_with([
            '[', ']', '{', '}', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`', '#', ',',
        ])
        || matches!(value, "-" | "?" | ":")
        || value.starts_with("- ")
        || value.starts_with("? ")
        || value.starts_with(": ")
        || value.contains(": ")
        || value.contains(" #")
        || value.ends_with(':')
        || (in_list && value.contains([',', '[', ']']))
}

/// Escreve um escalar, repetindo o tipo de aspas que já estava em uso.
fn render(value: &str, old: &str, in_list: bool) -> String {
    let style = old.chars().next().filter(|c| matches!(c, '"' | '\''));
    if style.is_none() && !needs_quotes(value, in_list) {
        return value.to_owned();
    }
    if style == Some('\'') && !value.contains(['\n', '\r', '\t']) {
        return format!("'{}'", value.replace('\'', "''"));
    }
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t");
    format!("\"{escaped}\"")
}

/// Como escrever as linhas de uma chave.
struct Style<'a> {
    token: &'a str,
    old_inline: &'a str,
    comment: &'a str,
    /// Recuo da lista em bloco que já existia.
    block_indent: Option<&'a str>,
    eol: &'a str,
}

impl<'a> Style<'a> {
    fn new(token: &'a str, eol: &'a str) -> Self {
        Self {
            token,
            old_inline: "",
            comment: "",
            block_indent: None,
            eol,
        }
    }

    fn render(&self, value: &Value) -> String {
        let Self {
            token,
            comment,
            eol,
            ..
        } = self;
        match value {
            Value::Scalar(v) => {
                format!(
                    "{token}: {}{comment}{eol}",
                    render(v, self.old_inline, false)
                )
            }
            Value::List(items) => match self.block_indent {
                Some(indent) if !items.is_empty() => {
                    let mut out = format!("{token}:{comment}{eol}");
                    for item in items {
                        out.push_str(&format!("{indent}- {}{eol}", render(item, "", false)));
                    }
                    out
                }
                _ => {
                    let items: Vec<String> = items.iter().map(|i| render(i, "", true)).collect();
                    format!("{token}: [{}]{comment}{eol}", items.join(", "))
                }
            },
            // não há como escrever o que não se entende
            Value::Unsupported => String::new(),
        }
    }
}

/// O valor de uma chave; `None` se ausente ou nula.
pub fn get(text: &str, key: &str) -> Option<Value> {
    let document = Document::parse(text)?;
    let entry = document.entry(key)?;
    document.value(&entry)
}

/// Uma chave do topo, para mostrar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub key: String,
    /// `None` quando vazia ou nula.
    pub value: Option<Value>,
    /// O valor como escrito, sem o recuo: é o que mostrar quando não se entende.
    pub raw: String,
}

/// As chaves do bloco, na ordem do arquivo. `None` sem bloco, ou quando há
/// linhas que não são de chave nenhuma: mostrar só o resto esconderia texto.
pub fn properties(text: &str) -> Option<Vec<Property>> {
    let document = Document::parse(text)?;
    let mut properties = Vec::new();
    let mut index = 1;
    while index < document.close {
        let Some(entry) = document.entry_at(index) else {
            if !is_comment_or_blank(document.lines[index]) {
                return None;
            }
            index += 1;
            continue;
        };
        let rest = document.lines[entry.start + 1..entry.end]
            .iter()
            .filter(|line| !is_comment_or_blank(line))
            .map(|line| line.trim());
        let raw: Vec<&str> = std::iter::once(entry.inline)
            .filter(|inline| !inline.is_empty())
            .chain(rest)
            .collect();
        properties.push(Property {
            key: unquote(entry.token),
            value: document.value(&entry),
            raw: raw.join(
                "
",
            ),
        });
        index = entry.end;
    }
    Some(properties)
}

/// O texto depois do frontmatter (o texto todo, se não houver).
pub fn body(text: &str) -> &str {
    match Document::parse(text) {
        Some(document) => {
            let head: usize = document.lines[..=document.close]
                .iter()
                .map(|line| line.len())
                .sum();
            &text[head..]
        }
        None => text,
    }
}

/// Grava (`Some`) ou remove (`None`) uma chave, criando o bloco se preciso.
/// Se o valor já é esse, devolve o texto sem alterações.
/// [`Value::Unsupported`] não é gravável e também não altera nada.
pub fn set(text: &str, key: &str, value: Option<&Value>) -> String {
    if value == Some(&Value::Unsupported) {
        return text.to_owned();
    }
    let eol = match text.split_once('\n') {
        Some((first, _)) if first.ends_with('\r') => "\r\n",
        _ => "\n",
    };
    let Some(document) = Document::parse(text) else {
        let Some(value) = value else {
            return text.to_owned();
        };
        let (bom, rest) = match text.strip_prefix('\u{feff}') {
            Some(rest) => ("\u{feff}", rest),
            None => ("", text),
        };
        let line = Style::new(key, eol).render(value);
        return format!("{bom}---{eol}{line}---{eol}{rest}");
    };
    let lines = &document.lines;
    let (start, end, replacement) = match document.entry(key) {
        Some(entry) => {
            if value.is_some() && document.value(&entry).as_ref() == value {
                return text.to_owned();
            }
            let old = &lines[entry.start + 1..entry.end];
            let style = Style {
                token: entry.token,
                old_inline: entry.inline,
                comment: entry.comment,
                block_indent: old
                    .iter()
                    .find(|line| entry.inline.is_empty() && is_item(line))
                    .map(|line| &line[..line.len() - line.trim_start().len()]),
                eol,
            };
            let mut replacement = value.map_or_else(String::new, |value| style.render(value));
            // comentários que estavam dentro do valor antigo continuam
            replacement.extend(
                old.iter()
                    .copied()
                    .filter(|line| line.trim_start().starts_with('#')),
            );
            (entry.start, entry.end, replacement)
        }
        None => {
            let Some(value) = value else {
                return text.to_owned();
            };
            let line = Style::new(key, eol).render(value);
            (document.close, document.close, line)
        }
    };
    let mut out = lines[..start].concat();
    out.push_str(&replacement);
    out.push_str(&lines[end..].concat());
    out
}

#[cfg(test)]
#[path = "frontmatter_tests.rs"]
mod tests;
