//! Adornos de uma linha: recuo, barras de citação e marcador de lista.

use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::preview::{ListMarker, UnitKind};

use super::{GUTTER, Row, heading_scale};
use crate::editor::{EditorMode, MarkdownEditor};
use crate::theme::callout_color;

/// Barra de citação mais o espaço depois dela.
const QUOTE_BAR: Pixels = px(15.);

impl MarkdownEditor {
    /// Recuo, barras de citação e marcador de lista em volta do texto.
    pub(super) fn render_row(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unit = row.unit;
        let base = self.appearance.font_size;
        let column = base * 1.6;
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

        let mut element = div().w_full().flex().items_stretch();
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
        // Revelada, a linha mostra o próprio recuo e marcador como texto.
        if !row.revealed && unit.list_depth > 0 {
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
        // Revelados, os marcadores crus ficam pendurados à esquerda, para o
        // texto não sair do lugar quando o cursor entra na linha.
        let hang = live_reveal.then(|| self.hang(row, window, cx)).flatten();
        element
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when_some(hang, |this, hang| this.ml(hang))
                    .child(content),
            )
            .into_any_element()
    }

    /// Quanto o texto de uma unidade revelada recua para a esquerda.
    fn hang(&self, row: &Row, window: &Window, cx: &App) -> Option<Pixels> {
        let unit = row.unit;
        let base = self.appearance.font_size;
        let (size, weight) = match unit.kind {
            UnitKind::Heading(level) => (base * heading_scale(level), FontWeight::SEMIBOLD),
            UnitKind::Paragraph
            | UnitKind::Raw
            | UnitKind::Blank
            | UnitKind::CalloutTitle(_) => (base, FontWeight::NORMAL),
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
        let hang = base * 1.6 * f32::from(unit.list_depth) - width;
        // O texto não passa da borda da janela.
        let room = base * GUTTER + QUOTE_BAR * f32::from(unit.quote_depth);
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
