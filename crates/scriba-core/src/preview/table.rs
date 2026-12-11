use super::Block;
use super::blocks::Walker;
use super::units::Unit;
use std::ops::Range;

use pulldown_cmark::Alignment;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnAlign {
    None,
    Left,
    Center,
    Right,
}

/// Células de uma tabela; cada uma é um bloco com seus segmentos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableModel {
    pub aligns: Vec<ColumnAlign>,
    /// A primeira linha é o cabeçalho.
    pub rows: Vec<Vec<Block>>,
}

/// As células de uma unidade [`UnitKind::Table`].
pub fn table(source: &str, unit: &Unit) -> Option<TableModel> {
    table_in(source, unit.range.clone(), true)
}

pub(super) fn table_in(source: &str, range: Range<usize>, references: bool) -> Option<TableModel> {
    let mut walker = Walker::new(source, true);
    walker.references = references;
    walker.run(range);
    let aligns = walker
        .aligns
        .iter()
        .map(|align| match align {
            Alignment::None => ColumnAlign::None,
            Alignment::Left => ColumnAlign::Left,
            Alignment::Center => ColumnAlign::Center,
            Alignment::Right => ColumnAlign::Right,
        })
        .collect();
    (!walker.rows.is_empty()).then_some(TableModel {
        aligns,
        rows: walker.rows,
    })
}
