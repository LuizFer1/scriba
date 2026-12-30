//! O aviso no lugar do conteúdo de um plugin que falhou.

use gpui_kit::component::{ActiveTheme as _, Icon, IconName, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::settings_page::parts;
use scriba_shell::theme::metrics::{
    PROBLEM_BUTTON, PROBLEM_ICON, PROBLEM_PADDING, RADIUS_MD, SPACE_2P5, SPACE_3, TEXT_BODY,
};

/// A largura do texto que ainda deixa o botão ao lado.
const TEXT: f32 = 260.;

/// `text` diz o que houve; `retry` tenta de novo, se dá para clicar.
pub(crate) fn problem<F>(text: SharedString, retry: Option<F>, cx: &App) -> AnyElement
where
    F: Fn(&mut Window, &mut App) + 'static,
{
    let theme = cx.theme();
    let icon = Icon::new(IconName::TriangleAlert)
        .size(zoomed(cx, PROBLEM_ICON))
        .text_color(theme.warning);
    div()
        .debug_selector(|| "plugin-problem".to_owned())
        .w_full()
        .h_flex()
        .flex_wrap()
        .gap(zoomed(cx, SPACE_2P5))
        .px(zoomed(cx, PROBLEM_PADDING))
        .py(zoomed(cx, SPACE_3))
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.sidebar)
        .text_size(zoomed(cx, TEXT_BODY))
        .text_color(theme.secondary_foreground)
        .child(
            // Numa coluna estreita o botão desce.
            div()
                .h_flex()
                .flex_grow(1.)
                .flex_basis(zoomed(cx, TEXT))
                .min_w_0()
                .gap(zoomed(cx, SPACE_2P5))
                .child(icon.flex_none())
                .child(div().flex_1().min_w_0().child(text)),
        )
        .when_some(retry, |this, retry| {
            let button = parts::button("plugin-retry", t("community.retry"), None, true, cx);
            let button = button
                .debug_selector(|| "plugin-retry".to_owned())
                .h(zoomed(cx, PROBLEM_BUTTON))
                .on_click(move |_, window, cx| retry(window, cx));
            // O clique não põe o cursor da nota no bloco.
            this.child(
                div()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(button),
            )
        })
        .into_any_element()
}
