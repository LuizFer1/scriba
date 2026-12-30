//! Adornos de uma linha: recuo, barras de citação e marcador de lista.

use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::preview::{self, ListMarker, Unit, UnitKind};

use super::{GUTTER, Row, heading_scale};
use crate::editor::{EditorMode, MarkdownEditor};
use crate::theme::callout_color;

/// Barra de citação mais o espaço depois dela.
pub(super) const QUOTE_BAR: Pixels = px(15.);
/// Grupo de hover da linha, que mostra a seta de dobra.
pub(super) const FOLD_GROUP: &str = "fold-row";

impl MarkdownEditor {
    /// No Live, o marcador de um item com `-`, `*` ou `+` continua desenhado
    /// mesmo com o cursor na linha, como no Obsidian. Devolve onde o texto
    /// começa, depois do recuo e do marcador. Na Fonte e na citação, não.
    pub(in crate::editor) fn kept_marker(&self, unit: &Unit, source: &str) -> Option<usize> {
        let bullet = matches!(unit.marker, Some(ListMarker::Bullet)) && unit.quote_depth == 0;
        (bullet && self.mode == EditorMode::LivePreview)
            .then(|| unit.range.start + unit.prefix_len(source))
    }

    /// O começo do texto revelado de uma linha cujo marcador fica desenhado.
    pub(super) fn marker_start(&self, row: &Row) -> Option<usize> {
        row.revealed
            .then(|| self.kept_marker(row.unit, row.source))
            .flatten()
    }

    /// Recuo, barras de citação e marcador de lista em volta do texto.
    pub(super) fn render_row(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unit = row.unit;
        let base = self.appearance.font_size;
        let column = self.list_column();
        let line = base * self.appearance.line_height;
        let live_reveal = row.revealed && self.mode == EditorMode::LivePreview;
        // Revelada, a citação mostra o próprio `>` no lugar da barra.
        let callout = unit.callout.map(|kind| callout_color(kind, cx));
        let border = if live_reveal {
            transparent_black()
        } else {
            callout.unwrap_or(cx.theme().border)
        };
        let content = self.render_content(row, window, cx);

        // Revelados, os marcadores crus ficam pendurados à esquerda, para o
        // texto não sair do lugar quando o cursor entra na linha.
        let kept = self.marker_start(row).is_some();
        let hang = (live_reveal && !kept)
            .then(|| self.hang(row, window, cx))
            .flatten();
        let mut element = div()
            .w_full()
            .relative()
            .flex()
            .items_stretch()
            .group(FOLD_GROUP)
            .children(self.render_fold_arrow(row, line, hang, cx))
            .children(self.render_list_guides(row, cx))
            .children(self.render_item_handle(row, line, cx));
        element = self.with_item_drop(element, row, cx);
        if let Some(color) = callout.filter(|_| self.mode != EditorMode::Source) {
            element = element.bg(color.opacity(0.08));
        }
        if self.mode != EditorMode::Source {
            for _ in 0..unit.quote_depth {
                element = element.child(
                    div()
                        .flex_none()
                        .w(px(3.))
                        .mr(QUOTE_BAR - px(3.))
                        .bg(border),
                );
            }
        }
        // Revelada, a linha mostra o próprio recuo e marcador como texto,
        // salvo o marcador que fica desenhado.
        if (!row.revealed || kept) && unit.list_depth > 0 {
            let marker = unit.marker.as_ref();
            let columns = unit.list_depth - u8::from(marker.is_some());
            if columns > 0 {
                element = element.child(div().flex_none().w(column * f32::from(columns)));
            }
            if let Some(marker) = marker {
                element = element.child(
                    div()
                        .flex_none()
                        .w(column)
                        .h(line)
                        .flex()
                        .items_center()
                        .child(self.render_marker(row, marker, cx)),
                );
            }
        }
        let folded =
            row.keyed && self.folds.is_folded(row.ix, unit) && self.mode != EditorMode::Source;
        element
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when_some(hang, |this, hang| this.ml(hang))
                    .child(content),
            )
            .when(folded, |this| {
                this.child(
                    div()
                        .flex_none()
                        .text_color(cx.theme().muted_foreground)
                        .child("…"),
                )
            })
            .into_any_element()
    }

    /// A seta à esquerda de um título dobrável: aparece ao pairar na linha, e
    /// fica sempre à vista quando a dobra está fechada.
    fn render_fold_arrow(
        &mut self,
        row: &Row,
        line: Pixels,
        hang: Option<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ix = row.ix;
        if !row.keyed
            || self.mode == EditorMode::Source
            || !preview::is_foldable(row.source, &self.units, ix)
        {
            return None;
        }
        let folded = self.folds.is_folded(ix, row.unit);
        let icon = if folded {
            IconName::ChevronRight
        } else {
            IconName::ChevronDown
        };
        let width = self.control_width();
        let room = self.gutter_room(row.unit.quote_depth);
        let arrow = div()
            .id(("fold", ix))
            .debug_selector(move || format!("fold-{ix}"))
            .absolute()
            .left((hang.unwrap_or_default() - width).max(-room))
            .w(width)
            .h(line)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(cx.theme().muted_foreground)
            .opacity(if folded { 1. } else { 0. })
            .group_hover(FOLD_GROUP, |this| this.opacity(1.))
            .hover(|this| this.opacity(1.))
            .child(Icon::new(icon).size(width * 0.6))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_fold(ix, cx);
                }),
            );
        Some(arrow.into_any_element())
    }

    /// Largura de uma coluna de lista (recuo e marcador).
    pub(super) fn list_column(&self) -> Pixels {
        self.appearance.font_size * 1.6
    }

    /// Largura dos controles à esquerda da linha (seta de dobra e alça).
    pub(super) fn control_width(&self) -> Pixels {
        self.appearance.font_size * 1.4
    }

    /// Até onde um controle ou texto pendurado pode passar da borda da lista.
    pub(super) fn gutter_room(&self, quote_depth: u8) -> Pixels {
        self.appearance.font_size * GUTTER + QUOTE_BAR * f32::from(quote_depth)
    }

    /// Quanto o texto de uma unidade revelada recua para a esquerda.
    fn hang(&self, row: &Row, window: &Window, cx: &App) -> Option<Pixels> {
        let unit = row.unit;
        let base = self.appearance.font_size;
        let (size, weight) = match unit.kind {
            UnitKind::Heading(level) => (
                base * heading_scale(level, self.compact),
                FontWeight::SEMIBOLD,
            ),
            UnitKind::Paragraph | UnitKind::Raw | UnitKind::Blank | UnitKind::CalloutTitle(_) => {
                (base, FontWeight::NORMAL)
            }
            _ => return None,
        };
        let prefix = &row.source[unit.range.start..][..unit.prefix_len(row.source)];
        if prefix.is_empty() && unit.list_depth == 0 {
            return None;
        }
        let run = TextRun {
            len: prefix.len(),
            font: Font {
                weight,
                ..font(self.text_family(cx))
            },
            color: cx.theme().foreground,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let width = window
            .text_system()
            .shape_line(prefix.to_owned().into(), size, &[run], None)
            .width;
        let hang = self.list_column() * f32::from(unit.list_depth) - width;
        let room = self.gutter_room(unit.quote_depth);
        Some(hang.max(-room))
    }

    fn render_marker(&self, row: &Row, marker: &ListMarker, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        match marker {
            ListMarker::Bullet => div()
                .pl(px(4.))
                .text_color(theme.muted_foreground)
                .child("•")
                .into_any_element(),
            ListMarker::Ordered(number) => div()
                .text_color(theme.muted_foreground)
                .child(number.clone())
                .into_any_element(),
            ListMarker::Task { done, .. } => {
                let ix = row.ix;
                let size = self.appearance.font_size * 1.05;
                let checkbox = div()
                    .id(("task", ix))
                    .size(size)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme.muted_foreground)
                    .when(*done, |this| {
                        this.bg(theme.primary).border_color(theme.primary).child(
                            Icon::new(IconName::Check)
                                .size(size * 0.8)
                                .text_color(theme.primary_foreground),
                        )
                    });
                if !row.keyed {
                    return checkbox.into_any_element();
                }
                checkbox
                    .debug_selector(move || format!("task-{ix}"))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_task(ix, cx);
                        }),
                    )
                    .into_any_element()
            }
        }
    }
}
