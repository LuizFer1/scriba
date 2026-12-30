//! Navegação do cursor: geometria das folhas, setas, Home/End e páginas.

use super::*;

/// Onde o cursor fica ao clicar no desenho de um bloco: o começo do corpo do
/// bloco `unit`; sem corpo, o fim da linha vazia dentro dele ou da que o abre.
fn first_body_line(text: &str, unit: &Unit) -> Option<usize> {
    let mut segments = unit.segments.iter();
    if let Some(body) = segments.find(|segment| segment.role == preview::Role::Content) {
        return Some(body.range.start);
    }
    let block = text.get(unit.range.clone())?;
    let blank = usize::from(block.lines().count() > 2);
    let before: usize = block.split_inclusive('\n').take(blank).map(str::len).sum();
    let line = block.lines().nth(blank).map_or(0, str::len);
    Some(unit.range.start + before + line)
}

impl MarkdownEditor {
    /// Põe o cursor no bloco de código `unit`, desenhado por outro, para a
    /// pessoa o editar.
    pub fn enter_block(&mut self, unit: usize, window: &mut Window, cx: &mut Context<Self>) {
        let units = self.units.clone();
        let Some(at) = units
            .get(unit)
            .and_then(|unit| first_body_line(self.text(), unit))
        else {
            return;
        };
        window.focus(&self.focus_handle, cx);
        self.select(at..at, cx);
    }

    /// A geometria da unidade, se o último quadro a desenhou com o texto atual
    /// e revelada como está agora.
    pub(super) fn leaf(
        &self,
        unit: usize,
        window: &Window,
    ) -> Option<(&LeafGeometry, &DisplayText)> {
        if self.frame.revision != self.revision {
            return None;
        }
        let key = leaf_key(unit, 0);
        let text = self.frame.texts.get(&key)?;
        if text.revealed != self.is_revealed(unit, window) {
            return None;
        }
        Some((self.frame.geometry.get(&key)?, &text.display))
    }

    /// Onde o cursor está no último quadro.
    pub(super) fn caret_point(&self, window: &Window) -> Option<(Point<Pixels>, &LeafGeometry)> {
        let unit = self.cursor_unit();
        let (geometry, display) = self.leaf(unit, window)?;
        let position = geometry.position_for_caret(Caret {
            index: display.to_display(self.cursor()),
            affinity: self.affinity,
        });
        Some((position, geometry))
    }

    pub(super) fn vertical(
        &mut self,
        down: bool,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let head = self.cursor();
        let unit = preview::unit_at(&self.units, head);
        let Some((position, geometry)) = self.caret_point(window) else {
            self.vertical_by_line(down, select, cx);
            return;
        };
        let x = self.goal_x.unwrap_or(position.x);
        let line = geometry.line_height();
        let y = if down {
            position.y + line * 1.5
        } else {
            position.y - line * 0.5
        };
        let bounds = geometry.bounds();
        if y > bounds.top() && y < bounds.bottom() {
            let caret = geometry.caret_for_position(point(x, y));
            let Some((_, display)) = self.leaf(unit, window) else {
                return;
            };
            let offset = display.to_source(caret.index);
            self.move_to(offset, select, cx);
            self.affinity = caret.affinity;
        } else {
            if !down
                && !select
                && self.is_first_body_unit(unit)
                && self.focus_last_field(window, cx)
            {
                return;
            }
            let next = self.next_visible(unit, down);
            let text = self.buffer.text();
            match next {
                Some(next) => {
                    let body = self.units[next].body(text);
                    let offset = if down { body.start } else { body.end };
                    self.move_to(offset, select, cx);
                    self.pending = Some(Pending::Edge {
                        unit: next,
                        top: down,
                        x,
                        select,
                    });
                }
                None => {
                    let body = self.units[unit].body(text);
                    let offset = if down { body.end } else { body.start };
                    self.move_to(offset, select, cx);
                }
            }
        }
        self.goal_x = Some(x);
    }

    /// Movimento vertical sem geometria: uma linha de origem, mesma coluna.
    pub(super) fn vertical_by_line(&mut self, down: bool, select: bool, cx: &mut Context<Self>) {
        let head = self.cursor();
        let text = self.buffer.text();
        let line = self.buffer.line_at(head);
        let column = text[line.start..head].chars().count();
        let target = if down {
            text[line.end..]
                .find('\n')
                .map(|at| self.buffer.line_at(line.end + at + 1))
        } else {
            line.start
                .checked_sub(1)
                .map(|previous| self.buffer.line_at(self.buffer.clip(previous)))
        };
        let offset = match target {
            Some(target) => text[target.clone()]
                .char_indices()
                .nth(column)
                .map_or(target.end, |(at, _)| target.start + at),
            None if down => text.len(),
            None => 0,
        };
        self.move_to(offset, select, cx);
    }

    /// Home/End na linha visual, que difere da linha de origem quando há quebra.
    pub(super) fn line_edge(
        &mut self,
        end: bool,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unit = self.cursor_unit();
        let hit = self.caret_point(window).map(|(position, geometry)| {
            let bounds = geometry.bounds();
            let far = px(100_000.);
            let x = if end {
                bounds.right() + far
            } else {
                bounds.left() - far
            };
            geometry.caret_for_position(point(x, position.y + geometry.line_height() / 2.))
        });
        let target = hit.and_then(|caret| {
            let (_, display) = self.leaf(unit, window)?;
            Some((display.to_source(caret.index), caret.affinity))
        });
        match target {
            Some((offset, affinity)) => {
                self.move_to(offset, select, cx);
                self.affinity = affinity;
            }
            None => {
                let line = self.buffer.line_at(self.cursor());
                let offset = if end { line.end } else { line.start };
                self.move_to(offset, select, cx);
            }
        }
    }

    pub(super) fn page(
        &mut self,
        down: bool,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewport = self.list.viewport_bounds();
        let step = (viewport.size.height - px(48.)).max(px(24.));
        let (mut position, half_line) = match self.caret_point(window) {
            Some((position, geometry)) => (position, geometry.line_height() / 2.),
            None => (viewport.origin, px(12.)),
        };
        position.x = self.goal_x.unwrap_or(position.x);
        position.y = (position.y + half_line)
            .max(viewport.top() + half_line)
            .min(viewport.bottom() - half_line);
        self.list.scroll_by(if down { step } else { -step });
        self.goal_x = Some(position.x);
        self.pending = Some(Pending::Page {
            position,
            down,
            select,
        });
        cx.notify();
    }
}
