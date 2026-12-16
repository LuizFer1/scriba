//! Executa uma visão da base: filtra, ordena, escolhe colunas e aplica o limite.
//!
//! Filtro não suportado ou erro de avaliação viram `Err` com o trecho, em vez
//! de linhas erradas com cara de certas.

use std::cmp::Ordering;

use super::eval::{BaseValue, EvalError, Row, compare, eval_filter, value_of};
use super::expr::ExprError;
use super::model::{Base, Direction, PropertyRef, View, ViewKind};
use super::parse::BaseError;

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

fn error(message: String) -> BaseError {
    BaseError { message, line: 1 }
}

fn eval_message(err: EvalError) -> String {
    match err {
        EvalError::Expr(ExprError::Unsupported(text)) => format!("não suportado: {text}"),
        EvalError::Expr(ExprError::Syntax(text)) => format!("expressão inválida: {text}"),
        EvalError::Unsupported(text) => format!("não suportado: {text}"),
    }
}

fn eval_error(err: EvalError) -> BaseError {
    error(eval_message(err))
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

/// Vazios vão para o fim, em qualquer direção; valores que não se comparam empatam.
fn cmp_values(a: &BaseValue, b: &BaseValue, direction: Direction) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    let order = compare(a, b).unwrap_or(Ordering::Equal);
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

/// Roda a visão `view` sobre as linhas.
pub fn run(base: &Base, view: usize, rows: &[Row]) -> Result<ViewResult, BaseError> {
    let view = base
        .views
        .get(view)
        .ok_or_else(|| error("visão inexistente".into()))?;
    if let ViewKind::Other(kind) = &view.kind {
        return Err(error(format!("não suportado: visão do tipo {kind}")));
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
