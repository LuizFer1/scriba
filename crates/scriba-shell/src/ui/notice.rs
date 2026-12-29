//! Avisos discretos dentro da janela.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, Theme, WindowExt as _};
use gpui_kit::*;

use crate::app::zoomed;
use crate::i18n::t;
use crate::theme::metrics::*;

/// Um aviso discreto dentro da janela.
pub fn notice(window: &mut Window, cx: &mut App, key: &str) {
    window.push_notification(Notification::new().message(t(key)), cx);
}

/// Um aviso que pede uma ação, com o círculo de alerta.
pub fn warn(window: &mut Window, cx: &mut App, key: &str) {
    let color = cx.theme().warning;
    notice_with(IconName::CircleAlert, color, window, cx, key);
}

/// Um aviso de que deu certo, com o visto verde.
pub fn done(window: &mut Window, cx: &mut App, key: &str) {
    let color = cx.theme().success;
    notice_with(IconName::CircleCheck, color, window, cx, key);
}

/// O aviso com um ícone colorido.
pub fn notice_with(icon: IconName, color: Hsla, window: &mut Window, cx: &mut App, key: &str) {
    let icon = Icon::new(icon).text_color(color);
    window.push_notification(Notification::new().message(t(key)).icon(icon), cx);
}

/// Um aviso com ícone, título e texto; `selector` o nomeia nos testes, e os
/// dois textos também, com o que dizem. O botão,
/// se houver, entra com `action`, e quem o põe tira a folga da direita: o
/// componente já deixa uma depois dele.
pub fn card(
    selector: &'static str,
    icon: IconName,
    color: fn(&Theme) -> Hsla,
    title: SharedString,
    text: SharedString,
    cx: &App,
) -> Notification {
    Notification::new()
        .border_color(cx.theme().input)
        .px(zoomed(cx, NOTICE_PADDING_X))
        .py(zoomed(cx, SPACE_3))
        .content(move |_, _, cx| {
            let theme = cx.theme();
            let icon = Icon::new(icon)
                .flex_none()
                .size(zoomed(cx, NOTICE_ICON))
                .text_color(color(theme));
            let named = |text: &SharedString| {
                let name = format!("{selector}-{text}");
                move || name
            };
            let title = div()
                .debug_selector(named(&title))
                .text_size(zoomed(cx, TEXT_BODY))
                .line_height(relative(CANVAS_LINE_HEIGHT))
                .font_semibold()
                .child(title.clone());
            let text = div()
                .debug_selector(named(&text))
                .text_size(zoomed(cx, TEXT_SMALL))
                .line_height(relative(NOTICE_LINE_HEIGHT))
                .text_color(theme.secondary_foreground)
                .child(text.clone());
            div()
                .h_flex()
                .debug_selector(move || selector.to_owned())
                .gap(zoomed(cx, NOTICE_GAP))
                .child(icon)
                .child(div().flex_1().min_w_0().child(title).child(text))
                .into_any_element()
        })
}

/// O botão de um aviso.
pub fn card_button(id: &'static str, label: SharedString, cx: &App) -> Button {
    let theme = cx.theme();
    Button::new(id)
        .outline()
        .debug_selector(move || id.to_owned())
        .flex_none()
        .max_w_full()
        .h(zoomed(cx, NOTICE_BUTTON))
        .px(zoomed(cx, SPACE_3))
        .rounded(px(RADIUS_MD))
        .border_color(theme.input)
        .bg(theme.popover)
        .text_color(theme.foreground)
        .accessibility_label(label.clone())
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(zoomed(cx, TEXT_BODY))
                .child(label),
        )
}
