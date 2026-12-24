//! Resumos por coluna de uma base: os nomes do Obsidian que o Scriba calcula.

use std::collections::HashSet;

use jiff::civil::DateTime;

use super::eval::BaseValue;

/// Resumo pedido para uma coluna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryKind {
    /// Todas as linhas, vazias ou não.
    Count,
    Sum,
    Average,
    Min,
    Max,
    /// Valores preenchidos.
    Filled,
    Empty,
    /// Valores distintos entre os preenchidos.
    Unique,
    /// Nome desconhecido ou fórmula customizada: mostrado como `—` com aviso.
    Unsupported,
}

impl SummaryKind {
    /// Lê o nome escrito no `.base`; o que não for conhecido é `Unsupported`.
    pub fn parse(name: &str) -> Self {
        match name.trim() {
            "Count" => Self::Count,
            "Sum" => Self::Sum,
            "Average" => Self::Average,
            "Min" => Self::Min,
            "Max" => Self::Max,
            "Filled" => Self::Filled,
            "Empty" => Self::Empty,
            "Unique" => Self::Unique,
            _ => Self::Unsupported,
        }
    }
}

/// Resultado de um resumo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SummaryValue {
    Number(f64),
    Date(DateTime),
    /// Não há valor para resumir (média ou mínimo sem dados).
    Absent,
    Unsupported,
}

/// Resume os valores de uma coluna. Vazios são ignorados; só números entram
/// em soma e média; Min e Max valem para números e, sem números, para datas.
pub fn summarize(kind: SummaryKind, values: &[BaseValue]) -> SummaryValue {
    let filled = || values.iter().filter(|v| !v.is_empty());
    let numbers: Vec<f64> = values
        .iter()
        .filter_map(|v| match v {
            BaseValue::Number(n) => Some(*n),
            _ => None,
        })
        .collect();
    match kind {
        SummaryKind::Count => count(values.len()),
        SummaryKind::Filled => count(filled().count()),
        SummaryKind::Empty => count(values.len() - filled().count()),
        SummaryKind::Unique => count(
            filled()
                .map(|v| format!("{v:?}"))
                .collect::<HashSet<_>>()
                .len(),
        ),
        SummaryKind::Sum => SummaryValue::Number(numbers.iter().sum()),
        SummaryKind::Average if numbers.is_empty() => SummaryValue::Absent,
        SummaryKind::Average => {
            SummaryValue::Number(numbers.iter().sum::<f64>() / numbers.len() as f64)
        }
        SummaryKind::Min => extreme(values, &numbers, f64::min, Ord::min),
        SummaryKind::Max => extreme(values, &numbers, f64::max, Ord::max),
        SummaryKind::Unsupported => SummaryValue::Unsupported,
    }
}

fn count(n: usize) -> SummaryValue {
    SummaryValue::Number(n as f64)
}

fn extreme(
    values: &[BaseValue],
    numbers: &[f64],
    pick_number: fn(f64, f64) -> f64,
    pick_date: fn(DateTime, DateTime) -> DateTime,
) -> SummaryValue {
    if let Some(n) = numbers.iter().copied().reduce(pick_number) {
        return SummaryValue::Number(n);
    }
    values
        .iter()
        .filter_map(BaseValue::as_date)
        .reduce(pick_date)
        .map_or(SummaryValue::Absent, SummaryValue::Date)
}
