//! As peças dos indicadores da barra de status. Cada feature registra os seus
//! com [`host::register_status_item`](super::host::register_status_item).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::*;

use super::tray::show_view;
use crate::app::zoomed;
use crate::i18n::t;
use crate::theme::metrics::{
    RADIUS_SM, SPACE_1P5, SPACE_2, STATUS_BUTTON, STATUS_CHIP, STATUS_ICON,
};

/// Um indicador: o ícone (em destaque enquanto conta) e os textos; o clique
/// abre `view`.
pub fn indicator(
    id: &'static str,
    icon: IconName,
    active: bool,
    view: &'static str,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .h_flex()
        .gap(zoomed(cx, SPACE_2))
        .cursor_pointer()
        .on_click(move |_, _, cx| cx.defer(move |cx| show_view(cx, view)))
        .child(
            Icon::new(icon)
                .size(zoomed(cx, STATUS_ICON))
                .text_color(if active {
                    theme.link
                } else {
                    theme.secondary_foreground
                }),
        )
}

/// O tempo de um indicador, no texto cheio.
pub fn time_text(text: String, cx: &App) -> Div {
    div().text_color(cx.theme().foreground).child(text)
}

/// O botão de 20 px que pausa, retoma ou para o que o indicador mostra.
pub fn indicator_button(id: &'static str, icon: IconName, tooltip: &str, cx: &App) -> Button {
    Button::new(id)
        .ghost()
        .size(zoomed(cx, STATUS_BUTTON))
        .px_0()
        .text_color(cx.theme().secondary_foreground)
        .child(Icon::new(icon).size(zoomed(cx, 11.)))
        .tooltip(t(tooltip))
}

/// A etiqueta de 22 px de algo que pede atenção.
pub fn chip(id: &'static str, icon: IconName, label: SharedString, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .h_flex()
        .h(zoomed(cx, STATUS_CHIP))
        .px(zoomed(cx, SPACE_2))
        .gap(zoomed(cx, SPACE_1P5))
        .rounded(px(RADIUS_SM + 1.))
        .cursor_pointer()
        .child(Icon::new(icon).size(zoomed(cx, STATUS_ICON)))
        .child(label)
}
