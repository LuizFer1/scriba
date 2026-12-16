//! Edição: tarefas, Enter, Backspace e recuo.

use super::*;

impl MarkdownEditor {
    pub(super) fn toggle_task(&mut self, unit: usize, cx: &mut Context<Self>) {
        if self.mode == EditorMode::Reading {
            return;
        }
        let Some(ListMarker::Task { done, state }) =
            self.units.get(unit).and_then(|unit| unit.marker.clone())
        else {
            return;
        };
        self.buffer
            .substitute(state.clone(), if done { " " } else { "x" });
        self.rebuild(cx);
        cx.emit(MarkdownEditorEvent::TaskToggled {
            offset: state.start,
            done: !done,
        });
        cx.emit(MarkdownEditorEvent::Changed);
    }

    /// O cursor está num bloco em que `-` e `>` não são marcadores.
    pub(super) fn literal(&self) -> bool {
        let unit = preview::unit_at(&self.units, self.cursor());
        self.units.get(unit).is_some_and(|unit| {
            matches!(
                unit.kind,
                UnitKind::Code { .. }
                    | UnitKind::Frontmatter
                    | UnitKind::Table
                    | UnitKind::Raw
                    | UnitKind::Rule
            )
        })
    }

    pub(super) fn line_break(buffer: &mut Buffer) {
        let eol = buffer.eol();
        buffer.insert(eol, EditKind::Typing);
    }

    pub(super) fn enter(&mut self, _: &Enter, _: &mut Window, cx: &mut Context<Self>) {
        let literal = self.literal();
        self.edit(cx, |buffer| {
            if literal {
                Self::line_break(buffer);
            } else {
                blocks::enter(buffer);
            }
        });
    }

    pub(super) fn backspace(&mut self, cx: &mut Context<Self>) {
        let literal = self.literal();
        self.edit(cx, |buffer| {
            if literal || !blocks::remove_marker(buffer) {
                buffer.backspace();
            }
        });
    }

    pub(super) fn indent(&mut self, cx: &mut Context<Self>) {
        let literal = self.literal();
        let spaces = self.options.indent_spaces;
        self.edit(cx, |buffer| {
            if literal || !blocks::indent(buffer, spaces) {
                buffer.indent(spaces);
            }
        });
    }

    pub(super) fn outdent(&mut self, cx: &mut Context<Self>) {
        let literal = self.literal();
        let spaces = self.options.indent_spaces;
        self.edit(cx, |buffer| {
            if literal || !blocks::outdent(buffer, spaces) {
                buffer.outdent(spaces);
            }
        });
    }
}
