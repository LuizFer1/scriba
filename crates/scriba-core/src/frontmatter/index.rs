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
                "aliases" | "alias" => {
                    // só o escalar solto é separado por vírgula
                    let loose = matches!(document.value(&entry), Some(Value::Scalar(_)))
                        && !entry.inline.starts_with(['"', '\'']);
                    if loose {
                        properties
                            .aliases
                            .extend(values.flat_map(|v| comma_parts(&v)));
                    } else {
                        properties.aliases.extend(values);
                    }
                }
                // Um `[[wikilink]]` já é um link.
                _ => properties
                    .values
                    .extend(values.filter(|v| !v.starts_with('[') && !v.contains("[["))),
            }
        }
        Some(properties)
    }
}

fn comma_parts(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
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
                    // o `[` mantém as aspas depois de vírgula valendo como aspas
                    let flow = format!("[{}", content(line));
                    text.push(' ');
                    text.push_str(&split_comment(&flow).0[1..]);
                }
            }
            let list = text.strip_prefix('[').unwrap_or(&text);
            split_list(list.strip_suffix(']').unwrap_or(list))
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::IndexedProperties;

    fn aliases(text: &str) -> Vec<String> {
        IndexedProperties::read(text).unwrap().aliases
    }

    #[test]
    fn loose_alias_scalar_splits_on_commas_but_quoted_does_not() {
        assert_eq!(aliases("---\naliases: A, B\n---\n"), ["A", "B"]);
        assert_eq!(aliases("---\naliases: \"A, B\"\n---\n"), ["A, B"]);
        assert_eq!(aliases("---\naliases:\n  - A, B\n---\n"), ["A, B"]);
    }

    #[test]
    fn continuation_line_keeps_quoted_items_after_a_comma() {
        let text = "---\ntags: [a,\n  b, \"c #d\"]\n---\n";
        assert_eq!(
            IndexedProperties::read(text).unwrap().tags,
            ["a", "b", "c", "d"]
        );
    }
}
