//! Executa uma visão da base: filtra, ordena, escolhe colunas e aplica o limite.
//!
//! Filtro não suportado ou erro de avaliação viram `Err` com o trecho, em vez
//! de linhas erradas com cara de certas.

use std::cmp::Ordering;

use super::eval::{BaseValue, EvalError, Row, eval_filter, value_of};
use super::expr::{ExprError, parse_expr};
use super::model::Filter;
use super::model::{Base, Direction, PropertyRef, View, ViewKind};
use super::parse::{BaseError, BaseErrorKind, shape_error};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub property: PropertyRef,
    pub label: String,
    /// `file.*` e `formula.*` não se editam.
    pub editable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResultRow {
    pub path: String,
    /// Um valor por coluna.
    pub cells: Vec<BaseValue>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViewResult {
    pub columns: Vec<Column>,
    pub rows: Vec<ResultRow>,
    /// Cards e lista rodam como tabela.
    pub drawn_as_table: bool,
}

fn eval_error(err: EvalError) -> BaseError {
    shape_error(match err {
        EvalError::Expr(ExprError::Syntax(text)) => BaseErrorKind::Syntax(text),
        EvalError::Expr(ExprError::Unsupported(text)) | EvalError::Unsupported(text) => {
            BaseErrorKind::Unsupported(text)
        }
    })
}

fn name_of(property: &PropertyRef) -> String {
    match property {
        PropertyRef::Note(name) => name.clone(),
        PropertyRef::File(name) => format!("file.{name}"),
        PropertyRef::Formula(name) => format!("formula.{name}"),
    }
}

fn column(base: &Base, property: &PropertyRef) -> Column {
    let display = base
        .properties
        .iter()
        .find(|(p, _)| p == property)
        .and_then(|(_, name)| name.clone());
    Column {
        property: property.clone(),
        label: display.unwrap_or_else(|| name_of(property)),
        editable: matches!(property, PropertyRef::Note(_)),
    }
}

fn columns(base: &Base, view: &View) -> Vec<Column> {
    if view.order.is_empty() {
        return vec![column(base, &PropertyRef::File("name".into()))];
    }
    view.order.iter().map(|p| column(base, p)).collect()
}

/// Posto do tipo: ordena de forma total valores que `compare` não relaciona.
fn rank(v: &BaseValue) -> u8 {
    match v {
        BaseValue::Bool(_) => 0,
        BaseValue::Number(_) => 1,
        _ if v.as_date().is_some() => 2,
        BaseValue::Text(_) => 3,
        _ => 4,
    }
}

/// Ordem total entre valores não vazios: por tipo, depois dentro do tipo.
fn total_cmp(a: &BaseValue, b: &BaseValue) -> Ordering {
    use BaseValue::{Bool, Number, Text};
    rank(a).cmp(&rank(b)).then_with(|| match (a, b) {
        (Bool(x), Bool(y)) => x.cmp(y),
        (Number(x), Number(y)) => x.total_cmp(y),
        (Text(x), Text(y)) if rank(a) == 3 => x.to_lowercase().cmp(&y.to_lowercase()),
        _ => match (a.as_date(), b.as_date()) {
            (Some(x), Some(y)) => x.cmp(&y),
            _ => Ordering::Equal,
        },
    })
}

/// Vazios vão para o fim, em qualquer direção; tipos diferentes seguem o posto do tipo.
fn cmp_values(a: &BaseValue, b: &BaseValue, direction: Direction) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    let order = total_cmp(a, b);
    match direction {
        Direction::Asc => order,
        Direction::Desc => order.reverse(),
    }
}

fn passes(base: &Base, view: &View, row: &Row) -> Result<bool, EvalError> {
    for filter in base.filters.iter().chain(&view.filters) {
        if !eval_filter(filter, row)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Linha com os valores das chaves de ordenação, calculados uma vez.
struct Keyed<'a> {
    row: &'a Row,
    keys: Vec<BaseValue>,
}

fn sort_keyed(items: &mut [Keyed], directions: &[Direction]) {
    items.sort_by(|a, b| {
        let mut by_keys = a
            .keys
            .iter()
            .zip(&b.keys)
            .zip(directions)
            .map(|((x, y), d)| cmp_values(x, y, *d));
        by_keys
            .find(|o| o.is_ne())
            .unwrap_or_else(|| a.row.path.cmp(&b.row.path))
    });
}

/// Lê cada folha uma vez, para o erro aparecer mesmo sem linhas.
fn check_filter(filter: &Filter) -> Result<(), BaseError> {
    match filter {
        Filter::And(list) | Filter::Or(list) | Filter::Not(list) => {
            list.iter().try_for_each(check_filter)
        }
        Filter::Expr(text) => parse_expr(text).map(drop).map_err(|e| match e {
            ExprError::Syntax(_) => shape_error(BaseErrorKind::Syntax(text.clone())),
            other => eval_error(EvalError::Expr(other)),
        }),
    }
}

/// Roda a visão `view` sobre as linhas.
pub fn run(base: &Base, view: usize, rows: &[Row]) -> Result<ViewResult, BaseError> {
    let view = base
        .views
        .get(view)
        .ok_or_else(|| shape_error(BaseErrorKind::NoView))?;
    if let ViewKind::Other(kind) = &view.kind {
        return Err(shape_error(BaseErrorKind::Unsupported(format!(
            "view {kind}"
        ))));
    }
    for filter in base.filters.iter().chain(&view.filters) {
        check_filter(filter)?;
    }
    for property in view
        .order
        .iter()
        .chain(view.sort.iter().map(|k| &k.property))
    {
        let unsupported = match property {
            PropertyRef::Formula(name) => Some(format!("formula.{name}")),
            PropertyRef::File(name) if !super::expr::FILE_FIELDS.contains(&name.as_str()) => {
                Some(format!("file.{name}"))
            }
            _ => None,
        };
        if let Some(name) = unsupported {
            return Err(shape_error(BaseErrorKind::Unsupported(name)));
        }
    }
    let columns = columns(base, view);
    let directions: Vec<Direction> = view.sort.iter().map(|k| k.direction).collect();
    let mut kept = Vec::new();
    for row in rows {
        if !passes(base, view, row).map_err(eval_error)? {
            continue;
        }
        let keys = view
            .sort
            .iter()
            .map(|k| value_of(row, &k.property))
            .collect::<Result<_, _>>()
            .map_err(eval_error)?;
        kept.push(Keyed { row, keys });
    }
    sort_keyed(&mut kept, &directions);
    kept.truncate(view.limit.unwrap_or(usize::MAX));
    let rows = kept
        .iter()
        .map(|k| cells(&columns, k.row))
        .collect::<Result<_, _>>()
        .map_err(eval_error)?;
    Ok(ViewResult {
        columns,
        rows,
        drawn_as_table: view.kind != ViewKind::Table,
    })
}

fn cells(columns: &[Column], row: &Row) -> Result<ResultRow, EvalError> {
    let cells = columns
        .iter()
        .map(|c| value_of(row, &c.property))
        .collect::<Result<_, _>>()?;
    Ok(ResultRow {
        path: row.path.clone(),
        cells,
    })
}

/// Reordena o resultado pela coluna `column` (clique no cabeçalho); fora do
/// intervalo não faz nada. Vazios no fim, empates pelo caminho.
pub fn sort_rows(result: &mut ViewResult, column: usize, direction: Direction) {
    if column >= result.columns.len() {
        return;
    }
    result.rows.sort_by(|a, b| {
        let by_cell = match (a.cells.get(column), b.cells.get(column)) {
            (Some(x), Some(y)) => cmp_values(x, y, direction),
            _ => Ordering::Equal,
        };
        by_cell.then_with(|| a.path.cmp(&b.path))
    });
}
