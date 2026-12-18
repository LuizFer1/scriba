//! O cabeçalho das vistas de tarefas, relatório e calendário: título de 20 px,
//! um resumo em cinza, controles na mesma linha e as abas de filtro.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::zoomed;
use crate::theme::metrics::{
    BUTTON_HEIGHT, CANVAS_LINE_HEIGHT, PILL_HEIGHT, PILL_MIN_WIDTH, RADIUS_MD, SPACE_2, SPACE_2P5,
    SPACE_3, SPACE_4, SPACE_6, SPACE_8, TEXT_BODY, TEXT_CAPTION, TEXT_SMALL, VIEW_TAB_HEIGHT,
    VIEW_TITLE, VIEW_TITLE_ROW,
};

/// A faixa do cabeçalho, com `bottom` px de folga embaixo; as linhas são os filhos.
pub(crate) fn header(bottom: f32, cx: &App) -> Div {
    div()
        .v_flex()
        .flex_none()
        .pt(zoomed(cx, SPACE_6))
        .px(zoomed(cx, SPACE_8))
        .pb(zoomed(cx, bottom))
        .gap(zoomed(cx, SPACE_4))
        .line_height(relative(CANVAS_LINE_HEIGHT))
}

/// A linha do título: o nome da vista e, ao lado, o resumo em cinza. Os
/// controles vêm depois, como filhos.
pub(crate) fn title_row(title: SharedString, summary: Option<SharedString>, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    div()
        .h_flex()
        .min_h(zoomed(cx, VIEW_TITLE_ROW))
        .gap(zoomed(cx, SPACE_3))
        .child(
            div()
                .text_size(zoomed(cx, VIEW_TITLE))
                .font_semibold()
                .child(title),
        )
        .children(summary.map(|summary| {
            div()
                .text_size(zoomed(cx, TEXT_BODY))
                .text_color(muted)
                .child(summary)
        }))
}

/// Um rótulo pequeno em cinza antes de um controle ("Agrupar por").
pub(crate) fn caption(text: SharedString, cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// Botão de 32 px com ícone, cheio no destaque ("Abrir a nota de hoje").
pub(crate) fn primary_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: SharedString,
    cx: &App,
) -> Button {
    sized(Button::new(id).primary(), icon, label, cx).font_semibold()
}

/// Botão de 32 px com contorno e ícone ("Exportar CSV", "Nova nota").
pub(crate) fn outline_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: SharedString,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    sized(Button::new(id).outline(), icon, label, cx)
        .bg(theme.popover)
        .border_color(theme.input)
}

fn sized(button: Button, icon: IconName, label: SharedString, cx: &App) -> Button {
    button
        .h(zoomed(cx, BUTTON_HEIGHT))
        .px(zoomed(cx, 14.))
        .gap(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, TEXT_BODY))
        .child(Icon::new(icon).size(zoomed(cx, 15.)))
        .child(label)
}

/// Botão só de texto, sem caixa ("Esta semana").
pub(crate) fn text_button(id: impl Into<ElementId>, label: SharedString, cx: &App) -> Button {
    Button::new(id)
        .ghost()
        .h(zoomed(cx, BUTTON_HEIGHT - 2.))
        .px(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, TEXT_BODY))
        .text_color(cx.theme().secondary_foreground)
        .child(label)
}

/// `text_button` com o ícone antes do rótulo ("Reorganizar").
pub(crate) fn icon_text_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: SharedString,
    cx: &App,
) -> Button {
    let icon = Icon::new(icon).size(zoomed(cx, 15.));
    text_button(id, label, cx).icon(icon)
}

/// A contagem de uma aba, em pílula; `alert` a pinta na cor de perigo.
pub(crate) fn pill(count: usize, alert: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let (background, color) = if alert {
        (theme.danger.opacity(0.16), theme.danger)
    } else {
        (crate::theme::selected(cx), theme.secondary_foreground)
    };
    div()
        .h_flex()
        .justify_center()
        .h(zoomed(cx, PILL_HEIGHT))
        .min_w(zoomed(cx, PILL_MIN_WIDTH))
        .px(zoomed(cx, 5.))
        .rounded_full()
        .bg(background)
        .text_color(color)
        .text_size(zoomed(cx, TEXT_CAPTION))
        .font_semibold()
        .child(count.to_string())
}

/// Uma aba de filtro de 32 px; a escolhida ganha fundo e negrito. A contagem
/// (`badge`) vem em pílula.
pub(crate) fn filter_tab(
    id: impl Into<ElementId>,
    label: SharedString,
    badge: Option<Div>,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let (hover, foreground) = (theme.accent, theme.foreground);
    div()
        .id(id)
        .h_flex()
        .flex_none()
        .h(zoomed(cx, VIEW_TAB_HEIGHT))
        .px(zoomed(cx, SPACE_3))
        .gap(zoomed(cx, SPACE_2))
        .rounded(px(RADIUS_MD))
        .text_size(zoomed(cx, TEXT_BODY))
        .cursor_pointer()
        .map(|tab| {
            if on {
                tab.bg(hover).text_color(foreground).font_semibold()
            } else {
                tab.text_color(theme.secondary_foreground)
                    .hover(move |style| style.bg(hover))
            }
        })
        .child(label)
        .children(badge)
}
