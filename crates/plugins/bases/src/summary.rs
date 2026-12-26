//! A linha de resumos da tabela: o resumo de cada coluna, lido das `summaries` da
//! visão. A escolha no menu do cabeçalho vale até a aba fechar e não grava o `.base`.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::table::TableState;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;
use scriba_features::bases::{PropertyRef, SummaryKind, SummaryValue, ViewResult, summarize};

use super::table::{BaseTable, COLUMN_WIDTH};
use scriba_shell::i18n::t;

/// Os resumos oferecidos no menu, com a chave do texto de cada um.
const CHOICES: [(SummaryKind, &str); 8] = [
    (SummaryKind::Count, "base.summary_count"),
    (SummaryKind::Sum, "base.summary_sum"),
    (SummaryKind::Average, "base.summary_average"),
    (SummaryKind::Min, "base.summary_min"),
    (SummaryKind::Max, "base.summary_max"),
    (SummaryKind::Filled, "base.summary_filled"),
    (SummaryKind::Empty, "base.summary_empty"),
    (SummaryKind::Unique, "base.summary_unique"),
];

#[derive(Default)]
pub struct Summaries {
    /// Os resumos escritos na visão.
    declared: Vec<(PropertyRef, String)>,
    /// A escolha do menu por propriedade (`None` tira o resumo); vale até a aba fechar.
    chosen: Vec<(PropertyRef, Option<SummaryKind>)>,
    /// O texto de cada coluna, na ordem das colunas.
    texts: Vec<String>,
}

impl Summaries {
    pub fn declare(&mut self, declared: Vec<(PropertyRef, String)>) {
        self.declared = declared;
    }

    pub fn texts(&self) -> &[String] {
        &self.texts
    }

    pub fn choose(&mut self, property: PropertyRef, kind: Option<SummaryKind>) {
        self.chosen.retain(|(key, _)| *key != property);
        self.chosen.push((property, kind));
    }

    /// Recalcula o texto de cada coluna de `result`.
    pub fn compute(&mut self, result: Option<&ViewResult>) {
        let Some(result) = result else {
            self.texts.clear();
            return;
        };
        let texts = result.columns.iter().enumerate().map(|(col, column)| {
            let Some(kind) = self.kind(&column.property) else {
                return String::new();
            };
            let cells = result.rows.iter().filter_map(|row| row.cells.get(col));
            show(summarize(kind, &cells.cloned().collect::<Vec<_>>()))
        });
        self.texts = texts.collect();
    }

    fn kind(&self, property: &PropertyRef) -> Option<SummaryKind> {
        if let Some((_, chosen)) = self.chosen.iter().find(|(key, _)| key == property) {
            return *chosen;
        }
        let declared = self.declared.iter().find(|(key, _)| key == property);
        declared.map(|(_, name)| SummaryKind::parse(name))
    }
}

fn show(value: SummaryValue) -> String {
    match value {
        SummaryValue::Number(n) if n.fract() == 0. => format!("{n}"),
        SummaryValue::Number(n) => format!("{:.2}", n),
        SummaryValue::Date(when) => when.to_string(),
        SummaryValue::Absent => String::new(),
        SummaryValue::Unsupported => "—".to_owned(),
    }
}

/// O menu do cabeçalho da coluna `col`.
pub fn menu(menu: PopupMenu, col: usize, table: &Entity<TableState<BaseTable>>) -> PopupMenu {
    let item = |label: SharedString, kind: Option<SummaryKind>| {
        let table = table.downgrade();
        PopupMenuItem::new(label).on_click(move |_, _, cx| {
            table
                .update(cx, |table, cx| {
                    table.delegate_mut().choose_summary(col, kind);
                    cx.notify();
                })
                .ok();
        })
    };
    let menu = menu.item(item(t("base.summary_none"), None));
    CHOICES.iter().fold(menu, |menu, (kind, key)| {
        menu.item(item(t(key), Some(*kind)))
    })
}

/// A linha de rodapé: cada célula tem a largura atual da coluna e a linha
/// acompanha a rolagem horizontal da tabela.
pub fn footer(texts: &[String], table: &Entity<TableState<BaseTable>>, cx: &App) -> Div {
    let theme = cx.theme();
    let table = table.read(cx);
    let cells = texts.iter().enumerate().map(|(col, text)| {
        let width = table.col_width(col).unwrap_or(px(COLUMN_WIDTH));
        div()
            .w(width)
            .flex_none()
            .px_2()
            .truncate()
            .child(text.clone())
    });
    let row = div()
        .h_flex()
        .ml(table.horizontal_scroll_handle.offset().x)
        .children(cells);
    div()
        .flex_none()
        .py_1()
        .overflow_hidden()
        .text_sm()
        .border_t_1()
        .border_color(theme.border)
        .text_color(theme.muted_foreground)
        .child(row)
}
