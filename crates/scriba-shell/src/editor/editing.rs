//! Edição: tarefas, Enter, Backspace e recuo.

use scriba_core::markup::code_ranges;

use super::*;

impl MarkdownEditor {
    /// Alt+Cima/Baixo: troca o item de lista sob o cursor, com os filhos, pelo
    /// irmão de cima ou de baixo.
    pub fn move_item(&mut self, up: bool, cx: &mut Context<Self>) {
        self.edit(cx, |buffer| {
            blocks::move_item(buffer, up);
        });
    }

    /// Soltar a alça de um item sobre outro: leva o item, com os filhos, para
    /// antes do item que começa em `target_line`.
    pub(super) fn move_item_to(
        &mut self,
        item_line: usize,
        target_line: usize,
        cx: &mut Context<Self>,
    ) {
        self.edit(cx, |buffer| {
            blocks::move_item_to(buffer, item_line, target_line);
        });
    }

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

    /// O cursor está dentro de código em linha (`` `x` ``).
    fn in_inline_code(&self) -> bool {
        let cursor = self.cursor();
        code_ranges(self.text())
            .iter()
            .any(|range| range.start < cursor && cursor < range.end)
    }

    /// Fecha um par digitado. Devolve `false` se o texto deve entrar normalmente.
    pub(super) fn auto_pair(&mut self, typed: &str, cx: &mut Context<Self>) -> bool {
        if !self.options.auto_pair || self.literal() {
            return false;
        }
        let inline_code = self.in_inline_code();
        let mut outcome = pairs::Outcome::Ignored;
        self.edit(cx, |buffer| {
            outcome = pairs::typed(buffer, typed, inline_code);
        });
        if outcome == pairs::Outcome::Skipped {
            self.close_completion(cx);
        }
        outcome != pairs::Outcome::Ignored
    }

    pub(super) fn backspace(&mut self, cx: &mut Context<Self>) {
        let literal = self.literal();
        let pairing = self.options.auto_pair && !literal && !self.in_inline_code();
        self.edit(cx, |buffer| {
            if pairing && pairs::backspace(buffer) {
                return;
            }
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
