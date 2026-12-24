//! Leitura do YAML de um `.base` para o [`Base`].

use saphyr::{LoadableYamlNode, Yaml};

use super::model::{Base, Direction, Filter, GroupBy, PropertyRef, SortKey, View, ViewKind};

/// O que deu errado; o texto para o usuário é montado pela interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseErrorKind {
    /// Recurso fora do subconjunto, com o trecho.
    Unsupported(String),
    /// Expressão de filtro inválida, com o trecho.
    Syntax(String),
    /// Estrutura de filtro desconhecida.
    InvalidFilter,
    NoView,
    NotAMap,
    /// Erro do YAML.
    Yaml(String),
}

/// Erro de leitura ou execução, com a linha (1 a 1) do YAML; erros de forma apontam a linha 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseError {
    pub kind: BaseErrorKind,
    pub line: usize,
}

pub(super) fn shape_error(kind: BaseErrorKind) -> BaseError {
    BaseError { kind, line: 1 }
}

/// Lê o texto de um `.base`. Arquivo vazio é uma base sem visões; chaves
/// desconhecidas são ignoradas.
pub fn parse(text: &str) -> Result<Base, BaseError> {
    let docs = Yaml::load_from_str(text).map_err(|e| BaseError {
        kind: BaseErrorKind::Yaml(e.info().to_string()),
        line: e.marker().line(),
    })?;
    let Some(root) = docs.first() else {
        return Ok(Base::default());
    };
    if root.is_null() {
        return Ok(Base::default());
    }
    if root.as_mapping().is_none() {
        return Err(shape_error(BaseErrorKind::NotAMap));
    }
    Ok(Base {
        filters: optional_filter(root)?,
        properties: properties(root),
        formulas: keys(root.as_mapping_get("formulas")),
        summaries: keys(root.as_mapping_get("summaries")),
        views: items(root.as_mapping_get("views"))
            .map(view)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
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

fn optional_filter(node: &Yaml) -> Result<Option<Filter>, BaseError> {
    node.as_mapping_get("filters").map(filter).transpose()
}

fn filter(node: &Yaml) -> Result<Filter, BaseError> {
    if let Some(expr) = node.as_str() {
        return Ok(Filter::Expr(expr.to_string()));
    }
    let invalid = || shape_error(BaseErrorKind::InvalidFilter);
    let map = node.as_mapping().ok_or_else(invalid)?;
    let mut entries = map.iter();
    let (Some((key, value)), None) = (entries.next(), entries.next()) else {
        return Err(invalid());
    };
    let list = value.as_sequence().ok_or_else(invalid)?;
    let children = list.iter().map(filter).collect::<Result<_, _>>()?;
    match key.as_str() {
        Some("and") => Ok(Filter::And(children)),
        Some("or") => Ok(Filter::Or(children)),
        Some("not") => Ok(Filter::Not(children)),
        _ => Err(invalid()),
    }
}

/// `None` para item que não é mapa.
fn view(node: &Yaml) -> Result<Option<View>, BaseError> {
    if node.as_mapping().is_none() {
        return Ok(None);
    }
    let kind = match text(node, "type").unwrap_or("table") {
        "table" => ViewKind::Table,
        "cards" => ViewKind::Cards,
        "list" => ViewKind::List,
        other => ViewKind::Other(other.to_string()),
    };
    Ok(Some(View {
        kind,
        name: text(node, "name").unwrap_or_default().to_string(),
        filters: optional_filter(node)?,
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
    }))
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
