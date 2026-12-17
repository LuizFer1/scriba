//! Tabelas.

use gpui_kit::base::text::editor_host::{BlockNode, ColumnAlign, FlowPosition, Table};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use scriba_core::preview::{self, ColumnAlign as ModelAlign};

use super::Row;
use crate::editor::{LeafText, MarkdownEditor};

impl MarkdownEditor {
    pub(super) fn render_table(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let table = preview::table(row.source, row.unit)?;
        let mut cell = 0;
        let mut rows = Vec::with_capacity(table.rows.len());
        let mut context = self.render_context(cx);
        let header_color = cx.theme().foreground;
        for (line, blocks) in table.rows.iter().enumerate() {
            let mut cells = Vec::with_capacity(blocks.len());
            for block in blocks {
                cell += 1;
                let display = self.block_display(row.source, block);
                let missing = self.missing_links(&block.links, row.origin);
                let (paragraph, mut colors, highlights) =
                    self.paragraph(row, cell, &display, &[], &missing, false, cx);
                cells.push(paragraph);
                // O cabeçalho do componente é apagado demais no tema escuro.
                if line == 0 && colors.is_empty() {
                    colors.push((0..display.text.len(), header_color));
                }
                if row.keyed || !block.links.is_empty() {
                    let key = row.leaf_key(cell);
                    context = context.with_foreground_ranges(key, colors.clone());
                    self.frame.texts.insert(
                        key,
                        LeafText {
                            display,
                            links: block.links.clone(),
                            origin: row.origin.cloned(),
                            missing,
                            revealed: false,
                            colors,
                            highlights,
                        },
                    );
                }
            }
            rows.push(cells);
        }
        let aligns = table
            .aligns
            .iter()
            .map(|align| match align {
                ModelAlign::None => ColumnAlign::None,
                ModelAlign::Left => ColumnAlign::Left,
                ModelAlign::Center => ColumnAlign::Center,
                ModelAlign::Right => ColumnAlign::Right,
            })
            .collect();
        let node = BlockNode::Table(Table::new(rows, aligns));
        let flow = FlowPosition::at(&[&node], 0, true);
        let id: ElementId = if row.keyed {
            ("table", row.ix).into()
        } else {
            ("embed-table", row.ix).into()
        };
        Some(node.render_with_id(id, flow, &context, window, cx))
    }
}
