//! Peças repetidas do casco: o botão quadrado só com ícone.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app;

/// Um botão de `size` px com o ícone de `icon_size`; ligado, fica com o fundo
/// de "sob o mouse" e o texto cheio, como no canvas.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    size: f32,
    icon_size: f32,
    on: bool,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    let (color, background) = if on {
        (theme.foreground, theme.accent)
    } else {
        (theme.muted_foreground, theme.transparent)
    };
    Button::new(id)
        .ghost()
        .size(app::zoomed(cx, size))
        .px_0()
        .when(on, |this| this.bg(background))
        .text_color(color)
        .child(Icon::new(icon).size(app::zoomed(cx, icon_size)))
}
