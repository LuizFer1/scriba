//! O `# Título` do começo da nota como título dela: fora do cursor, aparece
//! acima das propriedades, sem o `#`; com o cursor, volta ao seu lugar.
//! E o espaço curto depois de um título, no lugar da linha em branco.

use gpui_kit::*;
use scriba_core::preview::{DisplayText, Unit, UnitKind};

use super::heading_scale;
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

    /// O título no alto da nota; o clique leva o cursor ao fim dele.
    pub(super) fn render_leading_title(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let unit = &self.units[ix];
        let source = self.source.clone();
        let text = DisplayText::for_unit(&source, unit, false).text;
        let end = unit.body(&source).end;
        let base = self.appearance.font_size;
        div()
            .debug_selector(|| "leading-title".to_owned())
            .w_full()
            .mb(base * (TITLE_BOTTOM / CANVAS_TEXT))
            .text_size(base * heading_scale(1))
            .line_height(relative(1.3))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(crate::theme::heading(cx))
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus_handle, cx);
                    this.select(end..end, cx);
                }),
            )
            .child(text)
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
