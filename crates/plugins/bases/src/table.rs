//! A tabela de uma base: com linhas virtuais (só as visíveis são
//! desenhadas) e ordenação ao clicar no cabeçalho.

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::table::{Column, ColumnSort, TableDelegate, TableState};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use scriba_features::bases::{
    BaseValue, Direction, PropertyRef, ResultRow, SummaryKind, ViewResult, sort_rows,
};

use super::cell_edit::CellTarget;
use super::summary::{self, Summaries};
use scriba_shell::i18n::t;

pub const COLUMN_WIDTH: f32 = 180.;

/// O texto de uma célula.
pub fn cell_text(value: &BaseValue) -> String {
    match value {
        BaseValue::Null => String::new(),
        BaseValue::Bool(on) => on.to_string(),
        BaseValue::Number(number) => number.to_string(),
        BaseValue::Date(when) => when.to_string(),
        BaseValue::Text(text) => text.clone(),
        BaseValue::List(items) => items.iter().map(cell_text).collect::<Vec<_>>().join(", "),
    }
}

#[derive(Default)]
pub struct BaseTable {
    result: Option<ViewResult>,
    /// A ordem do resultado, para a coluna voltar a "sem ordenação".
    original: Vec<ResultRow>,
    /// Vale até a aba fechar; sobrevive a um resultado novo.
    sorted: Option<(usize, Direction)>,
    summaries: Summaries,
}

impl BaseTable {
    pub fn set(&mut self, result: ViewResult) {
        self.original = result.rows.clone();
        self.result = Some(result);
        if let Some((column, direction)) = self.sorted {
            self.sort(column, direction);
        }
        self.summaries.compute(self.result.as_ref());
    }

    /// Esquece a ordenação por coluna: o índice não vale em outra visão.
    pub fn forget_sort(&mut self) {
        self.sorted = None;
    }

    /// Os resumos escritos na visão.
    pub fn declare_summaries(&mut self, declared: Vec<(PropertyRef, String)>) {
        self.summaries.declare(declared);
    }

    /// Troca o resumo da coluna até a aba fechar; o `.base` não muda.
    pub fn choose_summary(&mut self, col: usize, kind: Option<SummaryKind>) {
        let column = self
            .result
            .as_ref()
            .and_then(|result| result.columns.get(col));
        if let Some(column) = column {
            self.summaries.choose(column.property.clone(), kind);
            self.summaries.compute(self.result.as_ref());
        }
    }

    pub fn summary_texts(&self) -> &[String] {
        self.summaries.texts()
    }

    pub fn clear(&mut self) {
        self.result = None;
        self.original.clear();
        self.summaries.compute(None);
    }

    fn sort(&mut self, column: usize, direction: Direction) {
        if let Some(result) = &mut self.result {
            sort_rows(result, column, direction);
        }
    }

    pub fn labels(&self) -> Vec<String> {
        let columns = self.result.iter().flat_map(|result| &result.columns);
        columns.map(|column| column.label.clone()).collect()
    }

    pub fn texts(&self) -> Vec<Vec<String>> {
        let rows = self.result.iter().flat_map(|result| &result.rows);
        rows.map(|row| row.cells.iter().map(cell_text).collect())
            .collect()
    }

    /// A célula `(row, col)` se for de uma propriedade da nota.
    pub fn target(&self, row: usize, col: usize) -> Option<CellTarget> {
        let result = self.result.as_ref()?;
        let column = result.columns.get(col)?;
        let PropertyRef::Note(key) = &column.property else {
            return None;
        };
        let row = result.rows.get(row)?;
        Some(CellTarget {
            path: row.path.clone(),
            key: key.clone(),
            label: column.label.clone(),
            value: row.cells.get(col)?.clone(),
        })
    }

    fn cell(&self, row: usize, col: usize) -> Option<&BaseValue> {
        self.result.as_ref()?.rows.get(row)?.cells.get(col)
    }
}

impl TableDelegate for BaseTable {
    fn columns_count(&self, _: &App) -> usize {
        self.result
            .as_ref()
            .map_or(0, |result| result.columns.len())
    }

    fn rows_count(&self, _: &App) -> usize {
        self.result.as_ref().map_or(0, |result| result.rows.len())
    }

    fn column(&self, col: usize, _: &App) -> Column {
        let column = self
            .result
            .as_ref()
            .and_then(|result| result.columns.get(col));
        let label = column
            .map(|column| column.label.clone())
            .unwrap_or_default();
        let sort = match self.sorted {
            Some((sorted, Direction::Asc)) if sorted == col => ColumnSort::Ascending,
            Some((sorted, Direction::Desc)) if sorted == col => ColumnSort::Descending,
            _ => ColumnSort::Default,
        };
        Column::new(format!("column-{col}"), label)
            .width(px(COLUMN_WIDTH))
            .sort(sort)
    }

    fn perform_sort(
        &mut self,
        col: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        self.sorted = match sort {
            ColumnSort::Ascending => Some((col, Direction::Asc)),
            ColumnSort::Descending => Some((col, Direction::Desc)),
            ColumnSort::Default => None,
        };
        match self.sorted {
            Some((column, direction)) => self.sort(column, direction),
            None => {
                if let Some(result) = &mut self.result {
                    result.rows = self.original.clone();
                }
            }
        }
        cx.notify();
    }

    fn render_th(
        &mut self,
        col: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let table = cx.entity();
        let label = self.column(col, cx).name;
        div()
            .size_full()
            .child(label)
            .context_menu(move |menu, _, _| summary::menu(menu, col, &table))
    }

    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        match self.cell(row, col) {
            // Enter ou duplo clique na célula alternam o valor.
            Some(BaseValue::Bool(on)) => Checkbox::new(("base-check", row * 1000 + col))
                .checked(*on)
                .into_any_element(),
            other => other.map(cell_text).unwrap_or_default().into_any_element(),
        }
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        h_flex()
            .size_full()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child(t("base.empty"))
    }
}
