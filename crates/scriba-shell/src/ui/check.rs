//! A caixa de marcar de uma tarefa.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::zoomed;

/// A caixa de marcar de uma tarefa, de `size` px; vencida fica na cor de perigo.
pub fn check_box(size: f32, done: bool, overdue: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let edge = if overdue {
        theme.danger
    } else {
        theme.muted_foreground
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(zoomed(cx, size))
        .rounded(px(size / 4.))
        .border(px(1.5))
        .map(|check| match done {
            true => check
                .bg(theme.primary)
                .border_color(theme.primary)
                .text_color(theme.primary_foreground)
                .child(Icon::new(IconName::Check).size(zoomed(cx, size - 3.))),
            false => check.border_color(edge),
        })
}
