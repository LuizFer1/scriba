//! Gravar uma célula de uma base no frontmatter da nota.

use scriba_core::frontmatter::{self, PropertyType, input_value};

/// A nota com a chave gravada; só as linhas da chave mudam (o bloco é criado
/// numa nota sem frontmatter). `None` para `file.*`, `formula.*`, chave vazia
/// ou entrada que o tipo não aceita.
pub fn write_cell(note_text: &str, key: &str, ty: PropertyType, input: &str) -> Option<String> {
    if key.is_empty() || key.starts_with("file.") || key.starts_with("formula.") {
        return None;
    }
    let value = input_value(ty, input)?;
    Some(frontmatter::set(note_text, key, Some(&value)))
}
