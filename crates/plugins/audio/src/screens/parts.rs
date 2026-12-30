//! O que se repete nas telas da transcrição: a barra de progresso, os botões
//! baixos e a escolha de um modelo.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::theme::metrics::{
    CHOICE_GAP, MODEL_NAME_LINE, PLUGIN_BADGE, PROGRESS_BAR, RADIUS_LG, RADIUS_MD, SPACE_0P5,
    SPACE_2, SPACE_3, TEXT_BODY, TEXT_CAPTION, THEME_RADIO,
};
use scriba_shell::ui::question;
use scriba_shell::views::header::content;
use scriba_shell::workspace::chrome::radio;

use super::texts;
use crate::transcribe::Model;

/// A barra de um trabalho em andamento, cheia até `fraction`.
pub(super) fn bar(fraction: f32, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let radius = zoomed(cx, PROGRESS_BAR / 2.);
    div()
        .id("progress")
        .role(Role::ProgressIndicator)
        .aria_numeric_value(f64::from((fraction * 100.).round()))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(100.)
        .h(zoomed(cx, PROGRESS_BAR))
        .w_full()
        .rounded(radius)
        .bg(theme.input)
        .child(
            div()
                .h_full()
                .w(relative(fraction.clamp(0., 1.)))
                .rounded(radius)
                .bg(theme.ring),
        )
}

/// Um botão baixo: `height` px, com o rótulo em `text` px.
pub(super) fn small(
    selector: String,
    label: SharedString,
    icon: Option<IconName>,
    (height, text): (f32, f32),
    outline: bool,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    let button = Button::new(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .flex_none()
        .h(zoomed(cx, height))
        .px(zoomed(cx, SPACE_3))
        .rounded(px(RADIUS_MD));
    let button = if outline {
        button
            .outline()
            .bg(theme.popover)
            .border_color(theme.input)
            .text_color(theme.foreground)
    } else {
        button.ghost().text_color(theme.secondary_foreground)
    };
    content(button, icon, label, text, cx)
}

/// O que um botão faz, uma vez só: o segundo clique de um duplo cairia no botão
/// que tomou o lugar deste, como "Descartar" no de "Cancelar".
pub(super) fn once(
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        if event.click_count() < 2 {
            act(window, cx);
        }
    }
}

/// O "Cancelar" de uma pergunta, com o nome dele.
pub(super) fn cancel(id: &'static str, cx: &App) -> (&'static str, Button) {
    let button = question::button(id, t("dialog.cancel"), cx)
        .ghost()
        .text_color(cx.theme().secondary_foreground)
        .on_click(|_, window, cx| window.close_dialog(cx));
    (id, button)
}

/// O nome de um modelo, com a etiqueta do recomendado.
pub(super) fn heading(model: &Model, recommended: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let badge = || {
        div()
            .h_flex()
            .flex_none()
            .h(zoomed(cx, PLUGIN_BADGE))
            .px(zoomed(cx, SPACE_2))
            .rounded_full()
            .text_size(zoomed(cx, TEXT_CAPTION))
            .bg(theme.accent)
            .text_color(theme.secondary_foreground)
            .child(t("transcribe.recommended"))
    };
    div()
        .h_flex()
        .gap(zoomed(cx, SPACE_2))
        .h(zoomed(cx, MODEL_NAME_LINE))
        .child(
            div()
                .text_size(zoomed(cx, TEXT_BODY))
                .font_semibold()
                .child(texts::of("name", model)),
        )
        .when(recommended, |this| this.child(badge()))
}

/// A moldura de uma lista num diálogo.
pub(super) fn framed(cx: &App) -> Div {
    div()
        .v_flex()
        .overflow_hidden()
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
}

/// Uma opção de um grupo: o círculo e, ao lado, `body`. Clicar em qualquer
/// parte, ou Espaço com o foco, escolhe. O leitor de tela diz `label` e a
/// descrição.
pub(super) fn choice(
    selector: String,
    (label, description): (SharedString, Option<SharedString>),
    on: bool,
    focus: &FocusHandle,
    body: impl IntoElement,
    cx: &App,
) -> Stateful<Div> {
    let toggled = if on { Toggled::True } else { Toggled::False };
    let alone = description.is_none();
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .role(Role::RadioButton)
        .aria_toggled(toggled)
        .aria_label(label)
        .when_some(description, |this, text| this.aria_description(text))
        .track_focus(focus)
        .cursor_pointer()
        .flex()
        .when(alone, |this| this.items_center())
        .flex_1()
        .min_w_0()
        .gap(zoomed(cx, SPACE_3))
        .child(
            div()
                .h_flex()
                .flex_none()
                .h(zoomed(cx, MODEL_NAME_LINE))
                .child(radio(on, THEME_RADIO, cx)),
        )
        .child(div().flex_1().min_w_0().v_flex().child(body))
}

/// A opção `at` de uma lista em [`framed`], de borda a borda. O anel de foco
/// vai por dentro: a moldura corta o que passa dela.
pub(super) fn listed(
    at: usize,
    option: Stateful<Div>,
    focus: &FocusHandle,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let ring = div()
        .absolute()
        .inset(zoomed(cx, SPACE_0P5))
        .rounded(px(RADIUS_MD))
        .border_2()
        .border_color(theme.ring);
    option
        .relative()
        .flex_none()
        .px(zoomed(cx, CHOICE_GAP))
        .when(at > 0, |this| this.border_t_1().border_color(theme.border))
        .when(ringed(focus, window), |this| this.child(ring))
}

pub(super) fn ringed(focus: &FocusHandle, window: &Window) -> bool {
    focus.is_focused(window) && window.last_input_was_keyboard()
}
