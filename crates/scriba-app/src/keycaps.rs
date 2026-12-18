//! Atalhos desenhados como teclas: um quadro por tecla, em fonte mono.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app;
use crate::i18n::t;
use crate::theme::metrics::{
    FOOTER_KEYS_DROP, HINTS_BAR, KEY_HINT_GAP, KEY_HINTS_GAP, KEYCAP_GAP, KEYCAP_SIZE, RADIUS_SM,
    TEXT_SMALL, TextCaption as _,
};

/// Uma tecla desenhada.
fn cap(key: &str, cx: &App) -> Div {
    let theme = cx.theme();
    let size = app::zoomed(cx, KEYCAP_SIZE);
    div()
        .h_flex()
        .justify_center()
        .h(size)
        .min_w(size)
        .px_1p5()
        .border_1()
        .border_color(theme.input)
        .bg(theme.popover)
        .rounded(px(RADIUS_SM))
        .font_family(theme.mono_font_family.clone())
        .text_caption()
        .text_color(theme.secondary_foreground)
        .child(key.to_owned())
}

fn row() -> Div {
    div().h_flex().flex_none().gap(px(KEYCAP_GAP))
}

/// `Ctrl+Shift+P, Alt+K` como teclas; acordes (`Ctrl+K Ctrl+S`) em sequência.
pub fn keycaps(shown: &str, cx: &App) -> Div {
    let mut caps = row().flex_wrap();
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
                .children(keys.into_iter().map(|key| cap(key, cx)));
        }
    }
    caps
}

/// Teclas que valem juntas ou em grupo (`↑ ↓`, `Alt ← →`), lado a lado.
pub fn keys<'a>(keys: impl IntoIterator<Item = &'a str>, cx: &App) -> Div {
    row().children(keys.into_iter().map(|key| cap(key, cx)))
}

/// As teclas de um rodapé de vista, que o desenho põe um pouco abaixo do
/// texto ao lado.
pub fn footer_keys<'a>(shown: impl IntoIterator<Item = &'a str>, cx: &App) -> Div {
    // O dobro em cima, com o bloco centrado, desce as teclas `FOOTER_KEYS_DROP`.
    keys(shown, cx).pt(app::zoomed(cx, 2. * FOOTER_KEYS_DROP))
}

/// A faixa ao pé de uma vista que leva os atalhos, recuada `inset` dos lados.
pub fn hints_bar(inset: f32, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .h_flex()
        .flex_none()
        .h(app::zoomed(cx, HINTS_BAR))
        .px(app::zoomed(cx, inset))
        .border_t_1()
        .border_color(theme.border)
        .text_size(app::zoomed(cx, TEXT_SMALL))
        .text_color(theme.muted_foreground)
}

/// Um rodapé de atalhos: cada item são as teclas e a chave de texto do que
/// fazem. Uma tecla que muda com o idioma ("Espaço") é a chave `key.*`.
pub fn key_hints(hints: &[(&[&'static str], &'static str)], cx: &App) -> Div {
    hint_items(hints, 0., cx)
}

/// `key_hints` para a faixa ao pé das vistas, com as teclas de `footer_keys`.
pub fn footer_hints(hints: &[(&[&'static str], &'static str)], cx: &App) -> Div {
    hint_items(hints, FOOTER_KEYS_DROP, cx)
}

/// Os itens, com as teclas `drop` px abaixo do centro (ver `footer_keys`).
fn hint_items(hints: &[(&[&'static str], &'static str)], drop: f32, cx: &App) -> Div {
    let items = hints.iter().map(|(caps, label)| {
        let caps: Vec<SharedString> = caps
            .iter()
            .map(|cap| match cap.starts_with("key.") {
                true => t(cap),
                false => SharedString::new_static(cap),
            })
            .collect();
        div()
            .h_flex()
            .flex_none()
            .gap(app::zoomed(cx, KEY_HINT_GAP))
            .child(keys(caps.iter().map(|cap| cap.as_ref()), cx).pt(app::zoomed(cx, 2. * drop)))
            .child(t(label))
    });
    div()
        .h_flex()
        .gap(app::zoomed(cx, KEY_HINTS_GAP))
        .overflow_hidden()
        .children(items)
}
