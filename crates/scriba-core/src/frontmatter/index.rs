//! Adaptador do índice de links: `tags`, `aliases` e os valores das outras
//! chaves, sobre o leitor comum, com a tolerância que o índice precisa (lista
//! em linha sem fechar ou em várias linhas, tags separadas por vírgula e espaço).

use super::Value;
use super::read::{
    Document, Entry, content, is_comment_or_blank, scalar, split_comment, split_list, unquote,
};

#[derive(Default)]
pub(crate) struct IndexedProperties {
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    /// Valores (escalares e itens de lista) das outras chaves.
    pub values: Vec<String>,
}

impl IndexedProperties {
    /// `None` sem bloco de frontmatter.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let document = Document::parse(text)?;
        let mut properties = Self::default();
        let mut index = 1;
        while index < document.close {
            let Some(entry) = document.entry_at(index) else {
                index += 1;
                continue;
            };
            index = entry.end;
            let values = raw_values(&document, &entry)
                .into_iter()
                .filter(|value| !value.is_empty());
            match unquote(entry.token).to_lowercase().as_str() {
                "tags" | "tag" => properties.tags.extend(values.flat_map(|v| tags_of(&v))),
                "aliases" | "alias" => properties.aliases.extend(values),
                // Um `[[wikilink]]` já é um link.
                _ => properties
                    .values
                    .extend(values.filter(|v| !v.starts_with('[') && !v.contains("[["))),
            }
        }
        Some(properties)
    }
}

fn tags_of(value: &str) -> Vec<String> {
    value
        .split([',', ' '])
        .map(|tag| tag.trim_start_matches('#').trim_end_matches('/'))
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Os valores da chave; lista em linha sem fechar ou em várias linhas vale até
/// onde a chave vai.
fn raw_values(document: &Document<'_>, entry: &Entry<'_>) -> Vec<String> {
    match document.value(entry) {
        Some(Value::Scalar(value)) => vec![value],
        Some(Value::List(items)) => items,
        Some(Value::Unsupported) if entry.inline.starts_with('[') => {
            let mut text = entry.inline.to_owned();
            for line in &document.lines[entry.start + 1..entry.end] {
                if !is_comment_or_blank(line) {
                    text.push(' ');
                    text.push_str(split_comment(content(line)).0);
                }
            }
            let list = text.strip_prefix('[').unwrap_or(&text);
            split_list(list.strip_suffix(']').unwrap_or(list))
        }
        _ => Vec::new(),
    }
}
