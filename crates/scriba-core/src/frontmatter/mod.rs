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

mod index;
mod read;
mod types;
mod write;

pub(crate) use index::IndexedProperties;
use read::{Document, is_comment_or_blank, unquote};
pub(crate) use types::parse_bool;
pub use types::{PropertyType, check, fixed_type, format, infer, input_value};
pub use write::{create_block, remove, rename, set};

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

#[cfg(test)]
mod tests;

#[cfg(test)]
mod types_tests;

#[cfg(test)]
mod write_tests;
