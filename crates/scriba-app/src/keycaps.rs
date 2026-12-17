//! Atalhos desenhados como teclas: um quadro por tecla, em fonte mono.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app;
use crate::theme::metrics::{KEYCAP_SIZE, RADIUS_SM, TextCaption as _};

/// `Ctrl+Shift+P, Alt+K` como teclas; acordes (`Ctrl+K Ctrl+S`) em sequência.
pub fn keycaps(shown: &str, cx: &App) -> Div {
    let theme = cx.theme();
    let (border, background, text) = (theme.input, theme.popover, theme.secondary_foreground);
    let font = theme.mono_font_family.clone();
    let size = app::zoomed(cx, KEYCAP_SIZE);
    let cap = |key: &str| {
        div()
            .h_flex()
            .justify_center()
            .h(size)
            .min_w(size)
            .px_1p5()
            .border_1()
            .border_color(border)
            .bg(background)
            .rounded(px(RADIUS_SM))
            .font_family(font.clone())
            .text_caption()
            .text_color(text)
            .child(key.to_owned())
    };
    let mut caps = div().h_flex().flex_wrap().flex_none().gap(px(3.));
    for (index, combination) in shown.split(", ").enumerate() {
        if index > 0 {
            caps = caps.child(div().text_caption().child("/"));
        }
        for (stroke_index, stroke) in combination.split_whitespace().enumerate() {
            let mut keys: Vec<&str> = stroke.split('+').collect();
            if stroke.ends_with('+') {
                keys.retain(|key| !key.is_empty());
                keys.push("+");
            }
            caps = caps
                .when(stroke_index > 0, |this| this.ml_1())
                .children(keys.into_iter().map(cap));
        }
    }
    caps
}
