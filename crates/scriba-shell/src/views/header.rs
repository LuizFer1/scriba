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
pub fn header(bottom: f32, cx: &App) -> Div {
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
pub fn title_row(title: SharedString, summary: Option<SharedString>, cx: &App) -> Div {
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
pub fn caption(text: SharedString, cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// Põe o rótulo no botão em `TEXT_BODY`: o kit troca o tamanho dado ao
/// `Button` pelo dele. O nome para o leitor de tela continua o do rótulo.
pub fn labeled(button: Button, label: SharedString, cx: &App) -> Button {
    content(button, None, label, TEXT_BODY, cx)
}

/// `labeled` com o ícone antes do rótulo, a 8 px, e o rótulo em `size` px.
pub(crate) fn content(
    button: Button,
    icon: Option<IconName>,
    label: SharedString,
    size: f32,
    cx: &App,
) -> Button {
    let icon = icon.map(|icon| Icon::new(icon).size(zoomed(cx, 15.)));
    button.accessibility_label(label.clone()).child(
        div()
            .h_flex()
            .gap(zoomed(cx, SPACE_2))
            .children(icon)
            .child(div().text_size(zoomed(cx, size)).child(label)),
    )
}

/// Botão de 32 px com ícone, cheio no destaque ("Abrir a nota de hoje").
pub fn primary_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: SharedString,
    cx: &App,
) -> Button {
    sized(Button::new(id).primary(), icon, label, cx).font_semibold()
}

/// Botão de 32 px com contorno e ícone ("Exportar CSV", "Nova nota").
pub fn outline_button(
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
    let button = button
        .h(zoomed(cx, BUTTON_HEIGHT))
        .px(zoomed(cx, 14.))
        .gap(zoomed(cx, SPACE_2))
        .child(Icon::new(icon).size(zoomed(cx, 15.)));
    labeled(button, label, cx)
}

/// Botão só de texto, sem caixa ("Esta semana").
pub fn text_button(id: impl Into<ElementId>, label: SharedString, cx: &App) -> Button {
    let button = Button::new(id)
        .ghost()
        .h(zoomed(cx, BUTTON_HEIGHT - 2.))
        .px(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_2))
        .text_color(cx.theme().secondary_foreground);
    labeled(button, label, cx)
}

/// `text_button` com o ícone antes do rótulo ("Reorganizar").
pub fn icon_text_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: SharedString,
    cx: &App,
) -> Button {
    let icon = Icon::new(icon).size(zoomed(cx, 15.));
    text_button(id, label, cx).icon(icon)
}

/// A contagem de uma aba, em pílula; `alert` a pinta na cor de perigo.
pub fn pill(count: usize, alert: bool, cx: &App) -> Div {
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
pub fn filter_tab(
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
