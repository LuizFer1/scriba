//! Tipos de propriedade: deduzidos do valor (e da chave, nas chaves que o
//! Scriba conhece) e conferidos contra o tipo registrado.

use serde::{Deserialize, Serialize};

use super::Value;
use crate::dates::When;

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

/// O tipo imposto à chave, que nenhum registro troca (`tags` e `aliases`).
pub fn fixed_type(key: &str) -> Option<PropertyType> {
    matches!(key, "tags" | "aliases").then_some(PropertyType::List)
}

/// O tipo de uma chave pelo valor (aspas não contam: `"12"` é número).
/// `tags` e `aliases` são sempre lista; `start`, `end`, `repeat` e `reminder`
/// só recebem tipos que `time::events` consegue ler.
pub fn infer(key: &str, value: &Value) -> PropertyType {
    if let Some(ty) = fixed_type(key) {
        return ty;
    }
    match (key, value) {
        (_, Value::List(_)) => PropertyType::List,
        ("repeat", _) | (_, Value::Unsupported) => PropertyType::Text,
        ("start" | "end", Value::Scalar(text)) => match When::parse(text) {
            Some(When::Date(_)) => PropertyType::Date,
            Some(When::DateTime(_)) => PropertyType::Datetime,
            None => PropertyType::Text,
        },
        ("reminder", Value::Scalar(text)) if text.trim().parse::<u32>().is_err() => {
            PropertyType::Text
        }
        (_, Value::Scalar(text)) => scalar_type(text),
    }
}

/// `true`/`false` na grafia que o YAML 1.2 e `time::events` aceitam.
pub(crate) fn parse_bool(text: &str) -> Option<bool> {
    match text {
        "true" | "True" | "TRUE" => Some(true),
        "false" | "False" | "FALSE" => Some(false),
        _ => None,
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
        _ => format(ty, input).map(Value::Scalar),
    }
}

/// Se o valor serve ao tipo. Um escalar serve à lista (lista de um item).
pub fn check(ty: PropertyType, value: &Value) -> bool {
    match (ty, value) {
        (PropertyType::List, Value::List(_) | Value::Scalar(_)) => true,
        (PropertyType::Text, Value::Scalar(_)) => true,
        (PropertyType::List | PropertyType::Text, _) | (_, Value::List(_) | Value::Unsupported) => {
            false
        }
        (_, Value::Scalar(text)) => format(ty, text).is_some(),
    }
}

/// A forma canônica do texto no tipo escalar; `None` se não serve a ele.
/// Checkbox é `true`/`false`, número fica como escrito, data é `AAAA-MM-DD`
/// e data-hora é `AAAA-MM-DDTHH:mm` (segundos são descartados: não use para
/// regravar um valor que ninguém editou).
pub fn format(ty: PropertyType, text: &str) -> Option<String> {
    let text = text.trim();
    match ty {
        PropertyType::Text => Some(text.to_owned()),
        PropertyType::List => None,
        PropertyType::Checkbox => parse_bool(text).map(|b| b.to_string()),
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
