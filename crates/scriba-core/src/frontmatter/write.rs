//! Escrita: troca só as linhas da chave alterada.

use super::Value;
use super::read::{Document, is_item, is_null};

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

fn eol(text: &str) -> &'static str {
    match text.split_once('\n') {
        Some((first, _)) if first.ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// Abre um bloco de frontmatter com uma chave no começo de uma nota que não
/// tem um (BOM e fim de linha do texto são respeitados).
pub fn create_block(text: &str, key: &str, value: &Value) -> String {
    if value == &Value::Unsupported {
        return text.to_owned();
    }
    let eol = eol(text);
    let (bom, rest) = match text.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", text),
    };
    let line = Style::new(&render(key, "", false), eol).render(value);
    format!("{bom}---{eol}{line}---{eol}{rest}")
}

/// Remove uma chave; sem a chave, devolve o texto como está.
pub fn remove(text: &str, key: &str) -> String {
    set(text, key, None)
}

/// Troca o nome de uma chave, no mesmo lugar e com o valor como está (mesmo um
/// que não se entende). `None` se a chave não existe, o novo nome está vazio ou
/// já é de outra chave.
pub fn rename(text: &str, old: &str, new: &str) -> Option<String> {
    let document = Document::parse(text)?;
    let entry = document.entry(old)?;
    if old == new {
        return Some(text.to_owned());
    }
    if new.is_empty() || document.entry(new).is_some() {
        return None;
    }
    let line = document.lines[entry.start];
    let token = render(new, entry.token, false);
    let mut out = document.lines[..entry.start].concat();
    out.push_str(&token);
    out.push_str(&line[entry.token.len()..]);
    out.push_str(&document.lines[entry.start + 1..].concat());
    Some(out)
}

/// Grava (`Some`) ou remove (`None`) uma chave, criando o bloco se preciso.
/// Se o valor já é esse, devolve o texto sem alterações.
/// [`Value::Unsupported`] não é gravável e também não altera nada.
pub fn set(text: &str, key: &str, value: Option<&Value>) -> String {
    if value == Some(&Value::Unsupported) {
        return text.to_owned();
    }
    let eol = eol(text);
    let Some(document) = Document::parse(text) else {
        return value.map_or_else(|| text.to_owned(), |value| create_block(text, key, value));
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
            let line = Style::new(&render(key, "", false), eol).render(value);
            (document.close, document.close, line)
        }
    };
    let mut out = lines[..start].concat();
    out.push_str(&replacement);
    out.push_str(&lines[end..].concat());
    out
}
