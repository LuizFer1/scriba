//! Tipos de propriedade: deduzidos do valor (e da chave, nas chaves que o
//! Scriba conhece) e conferidos contra o tipo registrado.

use serde::{Deserialize, Serialize};

use super::Value;
use crate::time::events::When;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyType {
    Text,
    List,
    Number,
    Checkbox,
    Date,
    Datetime,
}

/// O tipo de uma chave pelo valor. `tags` e `aliases` são sempre lista;
/// `start`, `end`, `repeat` e `reminder` seguem o que `time::events` lê.
pub fn infer(key: &str, value: &Value) -> PropertyType {
    match (key, value) {
        ("tags" | "aliases", _) | (_, Value::List(_)) => PropertyType::List,
        ("repeat", _) | (_, Value::Unsupported) => PropertyType::Text,
        (_, Value::Scalar(text)) => scalar_type(text),
    }
}

fn scalar_type(text: &str) -> PropertyType {
    [
        PropertyType::Checkbox,
        PropertyType::Number,
        PropertyType::Date,
        PropertyType::Datetime,
    ]
    .into_iter()
    .find(|&ty| format(ty, text).is_some())
    .unwrap_or(PropertyType::Text)
}

/// Se o valor serve ao tipo.
pub fn check(ty: PropertyType, value: &Value) -> bool {
    match (ty, value) {
        (PropertyType::List, Value::List(_)) => true,
        (PropertyType::Text, Value::Scalar(_)) => true,
        (PropertyType::List | PropertyType::Text, _) | (_, Value::List(_) | Value::Unsupported) => {
            false
        }
        (_, Value::Scalar(text)) => format(ty, text).is_some(),
    }
}

/// A forma canônica do texto no tipo escalar; `None` se não serve a ele.
/// Checkbox é `true`/`false`, número fica como escrito, data é `AAAA-MM-DD`
/// e data-hora é `AAAA-MM-DDTHH:mm`.
pub fn format(ty: PropertyType, text: &str) -> Option<String> {
    let text = text.trim();
    match ty {
        PropertyType::Text => Some(text.to_owned()),
        PropertyType::List => None,
        PropertyType::Checkbox => match text.to_ascii_lowercase().as_str() {
            word @ ("true" | "false") => Some(word.to_owned()),
            _ => None,
        },
        PropertyType::Number => text
            .parse::<f64>()
            .is_ok_and(f64::is_finite)
            .then(|| text.to_owned()),
        PropertyType::Date => match When::parse(text)? {
            When::Date(date) => Some(date.strftime("%Y-%m-%d").to_string()),
            When::DateTime(_) => None,
        },
        PropertyType::Datetime => match When::parse(text)? {
            When::DateTime(at) => Some(at.strftime("%Y-%m-%dT%H:%M").to_string()),
            When::Date(_) => None,
        },
    }
}
