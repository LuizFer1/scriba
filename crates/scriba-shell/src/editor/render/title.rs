//! O `# Título` do começo da nota como título dela, acima das propriedades:
//! sem o `#` fora do cursor, com ele quando o cursor entra.
//! E o espaço curto depois de um título, no lugar da linha em branco.

use gpui_kit::*;
use scriba_core::preview::{Unit, UnitKind};

use super::Row;
use crate::editor::{EditorMode, MarkdownEditor};
use crate::theme::metrics::{CANVAS_TEXT, HEADING_BOTTOM, TITLE_BOTTOM};

/// O índice da unidade `# Título` logo no começo, depois do frontmatter.
pub(in crate::editor) fn leading_title(units: &[Unit]) -> Option<usize> {
    let first = usize::from(units.first()?.kind == UnitKind::Frontmatter);
    let unit = units.get(first)?;
    let plain = unit.quote_depth == 0 && unit.list_depth == 0;
    (unit.kind == UnitKind::Heading(1) && plain).then_some(first)
}

impl MarkdownEditor {
    /// A unidade `# Título` logo no começo, depois do frontmatter, se houver.
    pub(super) fn leading_title(&self) -> Option<usize> {
        leading_title(&self.units)
    }

    /// O `# Título` desenhado no alto da nota, acima das propriedades. No
    /// Fonte ele fica no seu lugar, como o resto do texto.
    pub(in crate::editor) fn lifted_title(&self) -> Option<usize> {
        self.leading_title()
            .filter(|_| self.mode != EditorMode::Source)
    }

    /// O título no alto da nota. Com o cursor nele, mostra o `#` ali mesmo,
    /// pendurado à esquerda: nem o título nem as propriedades saem do lugar.
    pub(super) fn render_leading_title(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let source = self.source.clone();
        let units = self.units.clone();
        let row = Row {
            source: &source,
            unit: &units[ix],
            ix,
            revealed: self.is_revealed(ix, window),
            keyed: true,
            depth: 0,
            origin: None,
        };
        div()
            .debug_selector(|| "leading-title".to_owned())
            .w_full()
            .mb(self.appearance.font_size * (TITLE_BOTTOM / CANVAS_TEXT))
            .child(self.render_row(&row, window, cx))
            .into_any_element()
    }

    /// A linha em branco logo depois de um título desenhado no lugar: no
    /// canvas, o título tem só uma folga curta embaixo.
    pub(super) fn heading_gap(&self, ix: usize, revealed: bool) -> Option<AnyElement> {
        let follows_heading = ix
            .checked_sub(1)
            .and_then(|before| self.units.get(before))
            .is_some_and(|before| matches!(before.kind, UnitKind::Heading(_)));
        let blank = self.units.get(ix)?.kind == UnitKind::Blank;
        let shown = !revealed && self.mode != EditorMode::Source;
        (blank && follows_heading && shown && self.leading_title() != Some(ix - 1)).then(|| {
            div()
                .h(self.appearance.font_size * (HEADING_BOTTOM / CANVAS_TEXT))
                .into_any_element()
        })
    }
}
