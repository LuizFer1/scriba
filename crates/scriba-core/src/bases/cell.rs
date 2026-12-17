//! Gravar uma célula de uma base no frontmatter da nota.

use crate::frontmatter::{self, PropertyType, Value};

/// O valor de uma propriedade a partir do texto digitado, na forma canônica
/// do tipo; `None` se o texto não serve a ele. Na lista, os itens vêm
/// separados por vírgula.
pub fn input_value(ty: PropertyType, input: &str) -> Option<Value> {
    match ty {
        PropertyType::List => Some(Value::List(
            input
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_owned)
                .collect(),
        )),
        PropertyType::Text => Some(Value::Scalar(input.to_owned())),
        _ => frontmatter::format(ty, input).map(Value::Scalar),
    }
}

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
