//! Leitura do YAML de um `.base` para o [`Base`].

use saphyr::{LoadableYamlNode, Yaml};

use super::model::{Base, Direction, Filter, GroupBy, PropertyRef, SortKey, View, ViewKind};

/// Erro de leitura, com a linha (1 a 1) do YAML; erros de forma apontam a linha 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseError {
    pub message: String,
    pub line: usize,
}

pub(super) fn shape_error(message: &str) -> BaseError {
    BaseError {
        message: message.to_string(),
        line: 1,
    }
}

/// Lê o texto de um `.base`. Arquivo vazio é uma base sem visões; chaves
/// desconhecidas são ignoradas.
pub fn parse(text: &str) -> Result<Base, BaseError> {
    let docs = Yaml::load_from_str(text).map_err(|e| BaseError {
        message: e.info().to_string(),
        line: e.marker().line(),
    })?;
    let Some(root) = docs.first() else {
        return Ok(Base::default());
    };
    if root.is_null() {
        return Ok(Base::default());
    }
    if root.as_mapping().is_none() {
        return Err(shape_error("o arquivo .base deve ser um mapa"));
    }
    Ok(Base {
        filters: root.as_mapping_get("filters").and_then(filter),
        properties: properties(root),
        formulas: keys(root.as_mapping_get("formulas")),
        summaries: keys(root.as_mapping_get("summaries")),
        views: items(root.as_mapping_get("views"))
            .filter_map(view)
            .collect(),
    })
}

fn items<'a>(node: Option<&'a Yaml<'a>>) -> impl Iterator<Item = &'a Yaml<'a>> {
    node.and_then(Yaml::as_sequence).into_iter().flatten()
}

fn text<'a>(node: &'a Yaml<'a>, key: &str) -> Option<&'a str> {
    node.as_mapping_get(key)?.as_str()
}

/// Chaves de um mapa, como texto.
fn keys(node: Option<&Yaml>) -> Vec<String> {
    let Some(map) = node.and_then(Yaml::as_mapping) else {
        return Vec::new();
    };
    map.keys()
        .filter_map(|k| k.as_str().map(str::to_string))
        .collect()
}

fn properties(root: &Yaml) -> Vec<(PropertyRef, Option<String>)> {
    let Some(map) = root.as_mapping_get("properties").and_then(Yaml::as_mapping) else {
        return Vec::new();
    };
    map.iter()
        .filter_map(|(key, value)| {
            let name = PropertyRef::parse(key.as_str()?);
            Some((name, text(value, "displayName").map(str::to_string)))
        })
        .collect()
}

fn filter(node: &Yaml) -> Option<Filter> {
    if let Some(expr) = node.as_str() {
        return Some(Filter::Expr(expr.to_string()));
    }
    let map = node.as_mapping()?;
    let (key, value) = map.iter().next()?;
    let children = || {
        value
            .as_sequence()
            .into_iter()
            .flatten()
            .filter_map(filter)
            .collect()
    };
    match key.as_str()? {
        "and" => Some(Filter::And(children())),
        "or" => Some(Filter::Or(children())),
        "not" => Some(Filter::Not(children())),
        _ => None,
    }
}

fn view(node: &Yaml) -> Option<View> {
    node.as_mapping()?;
    let kind = match text(node, "type").unwrap_or("table") {
        "table" => ViewKind::Table,
        "cards" => ViewKind::Cards,
        "list" => ViewKind::List,
        other => ViewKind::Other(other.to_string()),
    };
    Some(View {
        kind,
        name: text(node, "name").unwrap_or_default().to_string(),
        filters: node.as_mapping_get("filters").and_then(filter),
        order: items(node.as_mapping_get("order"))
            .filter_map(|p| Some(PropertyRef::parse(p.as_str()?)))
            .collect(),
        sort: items(node.as_mapping_get("sort"))
            .filter_map(sort_key)
            .collect(),
        limit: node
            .as_mapping_get("limit")
            .and_then(Yaml::as_integer)
            .and_then(|n| usize::try_from(n).ok()),
        summaries: view_summaries(node),
        group_by: node.as_mapping_get("groupBy").and_then(group_by),
    })
}

fn direction(node: &Yaml) -> Direction {
    match text(node, "direction") {
        Some(d) if d.eq_ignore_ascii_case("desc") => Direction::Desc,
        _ => Direction::Asc,
    }
}

fn sort_key(node: &Yaml) -> Option<SortKey> {
    Some(SortKey {
        property: PropertyRef::parse(text(node, "property")?),
        direction: direction(node),
    })
}

fn group_by(node: &Yaml) -> Option<GroupBy> {
    Some(GroupBy {
        property: PropertyRef::parse(text(node, "property")?),
        direction: direction(node),
    })
}

fn view_summaries(node: &Yaml) -> Vec<(PropertyRef, String)> {
    let Some(map) = node.as_mapping_get("summaries").and_then(Yaml::as_mapping) else {
        return Vec::new();
    };
    map.iter()
        .filter_map(|(k, v)| Some((PropertyRef::parse(k.as_str()?), v.as_str()?.to_string())))
        .collect()
}
