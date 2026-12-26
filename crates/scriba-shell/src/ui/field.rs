//! As peças de um campo de formulário com erro.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::i18n::t;
use crate::theme::metrics::{FIELD_ERROR_ICON, TextCaption as _};

/// A mensagem de erro de um campo: ícone e texto em danger.
pub fn field_error(key: &str, selector: &'static str, cx: &App) -> Div {
    let danger = cx.theme().danger;
    h_flex()
        .debug_selector(move || selector.to_owned())
        .gap_1()
        .items_center()
        .text_color(danger)
        // O círculo de alerta de 13 px dos erros de campo no desenho.
        .child(Icon::new(IconName::CircleAlert).size(px(FIELD_ERROR_ICON)))
        .child(div().text_caption().child(t(key)))
}

/// A borda danger num campo errado; sem o anel de foco, que a cobriria.
pub fn marked(input: Input, invalid: bool, cx: &App) -> Input {
    input.when(invalid, |input| {
        input.border_color(cx.theme().danger).focus_bordered(false)
    })
}

/// A borda danger de um campo com erro.
pub fn invalid_border(field: Div, invalid: bool, cx: &App) -> Div {
    field.when(invalid, |field| {
        field
            .border_1()
            .border_color(cx.theme().danger)
            .rounded_md()
    })
}
