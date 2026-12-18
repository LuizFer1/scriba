//! A parte de cor da página Aparência: os cartões de tema, as cores com nome,
//! a faixa "Onde a cor aparece" e a miniatura da janela na prévia.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::parts;
use crate::app::{self, zoomed};
use crate::i18n::t;
use crate::settings::ThemeChoice;
use crate::theme::metrics::{
    ACCENT_RING, ACCENT_SLOT, ACCENT_SWATCH, APPEARANCE_PREVIEW, FOCUS_SAMPLE, RADIUS_LG,
    RADIUS_MD, RADIUS_SM, SETTINGS_CONTROL, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3,
    SPACE_4, TASK_CHECKBOX, TEXT_BODY, TEXT_CAPTION, TEXT_LARGE, THEME_RADIO, THEME_THUMB,
};
use crate::theme::{self, Preview};
use crate::workspace::chrome::switch;

pub(super) const THEMES: [(ThemeChoice, &str, &str); 3] = [
    (
        ThemeChoice::System,
        "settings.theme.system",
        "settings.theme.system.help",
    ),
    (
        ThemeChoice::Light,
        "settings.theme.light",
        "settings.theme.light.help",
    ),
    (
        ThemeChoice::Dark,
        "settings.theme.dark",
        "settings.theme.dark.help",
    ),
];

/// O nome de cada cor, na ordem de `theme::ACCENT_PRESETS`.
pub(super) const ACCENT_NAMES: [&str; theme::ACCENT_PRESETS.len()] = [
    "settings.accent.orange",
    "settings.accent.blue",
    "settings.accent.violet",
    "settings.accent.teal",
    "settings.accent.green",
    "settings.accent.pink",
];

/// A ordem em que as cores aparecem: o laranja, padrão, fica entre o verde e o rosa.
const ACCENT_ORDER: [usize; theme::ACCENT_PRESETS.len()] = [1, 2, 3, 4, 0, 5];

/// O índice do preset escolhido; `None` (o padrão) é o laranja.
pub(super) fn chosen_accent(cx: &App) -> Option<usize> {
    match app::settings(cx).appearance.accent.as_deref() {
        None => Some(0),
        Some(chosen) => theme::ACCENT_PRESETS.iter().position(|hex| *hex == chosen),
    }
}

/// Uma linha de 4 px (6 px no título) com `width` da largura disponível.
fn bar(height: f32, width: f32, color: Hsla, cx: &App) -> Div {
    div()
        .h(zoomed(cx, height))
        .w(relative(width))
        .flex_none()
        .rounded(px(2.))
        .bg(color)
}

/// A janela de um modo em miniatura: barra lateral, título e duas linhas.
fn thumbnail(colors: &Preview, accent: Hsla, cx: &App) -> Div {
    let side = colors.muted.opacity(0.5);
    let text = colors.muted.opacity(0.6);
    div()
        .h_flex()
        .items_start()
        .size_full()
        .bg(colors.background)
        .child(
            div()
                .v_flex()
                .h_full()
                .w(relative(0.26))
                .gap(zoomed(cx, 5.))
                .py(zoomed(cx, SPACE_2P5))
                .px(zoomed(cx, 7.))
                .bg(colors.sidebar)
                .border_r_1()
                .border_color(colors.border)
                .child(bar(4., 0.8, side, cx))
                .child(bar(4., 0.6, side, cx))
                .child(bar(4., 0.7, accent, cx)),
        )
        .child(
            div()
                .v_flex()
                .flex_1()
                .gap(zoomed(cx, SPACE_1P5))
                .p(zoomed(cx, SPACE_3))
                .child(bar(6., 0.55, colors.text, cx))
                .child(bar(4., 0.9, text, cx))
                .child(bar(4., 0.75, text, cx)),
        )
}

/// A miniatura de cada escolha; a do sistema mostra metade clara e metade escura.
fn miniature(choice: ThemeChoice, cx: &App) -> Div {
    let accent = cx.theme().ring;
    let light = theme::preview(false, cx);
    let dark = theme::preview(true, cx);
    let frame = div()
        .h(zoomed(cx, THEME_THUMB))
        .w_full()
        .flex_none()
        .overflow_hidden()
        .border_b_1()
        .border_color(cx.theme().border);
    match choice {
        ThemeChoice::Light => frame.child(thumbnail(&light, accent, cx)),
        ThemeChoice::Dark => frame.child(thumbnail(&dark, accent, cx)),
        // Cada metade recorta a mesma miniatura inteira, no lado dela.
        ThemeChoice::System => frame.relative().children([
            div()
                .absolute()
                .inset_0()
                .child(thumbnail(&dark, accent, cx)),
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .w_1_2()
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(2.))
                        .child(thumbnail(&light, accent, cx)),
                ),
        ]),
    }
}

/// O círculo de escolha: cheio na cor de foco quando escolhido.
fn radio(on: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let size = zoomed(cx, THEME_RADIO);
    div().size(size).flex_none().rounded_full().map(|this| {
        if on {
            this.border(zoomed(cx, 5.)).border_color(theme.ring)
        } else {
            this.border(zoomed(cx, 1.5))
                .border_color(theme.muted_foreground)
        }
    })
}

/// Os três cartões de tema, lado a lado.
pub(super) fn theme_cards(cx: &App) -> Div {
    let current = app::settings(cx).appearance.theme;
    let theme = cx.theme();
    let cards = THEMES.into_iter().map(|(choice, key, help)| {
        let on = choice == current;
        div()
            .id(key)
            .debug_selector(|| key.to_owned())
            .v_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .bg(theme.sidebar)
            .cursor_pointer()
            .map(|this| {
                if on {
                    this.border_2().border_color(theme.ring)
                } else {
                    this.m(px(1.)).border_1().border_color(theme.input)
                }
            })
            .child(miniature(choice, cx))
            .child(
                div()
                    .h_flex()
                    .gap(zoomed(cx, SPACE_2P5))
                    .py(zoomed(cx, SPACE_2P5))
                    .px(zoomed(cx, SPACE_3))
                    .child(radio(on, cx))
                    .child(
                        div()
                            .v_flex()
                            .child(
                                div()
                                    .text_size(zoomed(cx, TEXT_LARGE))
                                    .when(on, |this| this.font_semibold())
                                    .child(t(key)),
                            )
                            .child(
                                div()
                                    .text_size(zoomed(cx, TEXT_CAPTION))
                                    .text_color(theme.muted_foreground)
                                    .child(t(help)),
                            ),
                    ),
            )
            .on_click(move |_, _, cx| {
                app::update_settings(cx, |settings| settings.appearance.theme = choice);
            })
    });
    div()
        .h_flex()
        .items_stretch()
        .gap(zoomed(cx, SPACE_3))
        .children(cards)
}

/// Uma cor com o nome embaixo; a escolhida ganha anel e marca.
fn swatch(index: usize, on: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let hex = theme::ACCENT_PRESETS[index];
    // O anel fica fora do círculo, como a sombra do canvas: a caixa reserva o
    // lugar dele, e a folga em volta desconta o anel.
    let ring = zoomed(cx, ACCENT_RING);
    div()
        .id(("accent", index))
        .debug_selector(move || format!("accent-{index}"))
        .v_flex()
        .items_center()
        .w(zoomed(cx, ACCENT_SLOT))
        .gap(zoomed(cx, SPACE_1P5 - ACCENT_RING))
        .cursor_pointer()
        .child(
            div()
                .size(zoomed(cx, ACCENT_SWATCH) + ring * 2.)
                .p(ring / 2.)
                .rounded_full()
                .border(ring / 2.)
                .border_color(if on {
                    theme.foreground
                } else {
                    transparent_black()
                })
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .bg(theme::swatch(hex))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(on, |this| {
                            this.child(
                                Icon::new(IconName::Check)
                                    .size(zoomed(cx, 16.))
                                    .text_color(theme::readable_on(hex)),
                            )
                        }),
                ),
        )
        .child(
            div()
                .text_size(zoomed(cx, TEXT_CAPTION))
                .map(|this| {
                    if on {
                        this.font_semibold()
                    } else {
                        this.text_color(theme.muted_foreground)
                    }
                })
                .child(t(ACCENT_NAMES[index])),
        )
        .on_click(move |_, _, cx| {
            app::update_settings(cx, |settings| {
                settings.appearance.accent = (index != 0).then(|| hex.to_owned());
            });
        })
}

/// O cartão das cores, com a faixa de onde a cor aparece embaixo.
pub(super) fn accent_card(cx: &App) -> Div {
    let chosen = chosen_accent(cx);
    let theme = cx.theme();
    let warnings = theme::file_warnings(cx);
    parts::frame(cx)
        .child(
            div()
                .h_flex()
                .gap(zoomed(cx, SPACE_1))
                .pt(zoomed(cx, SPACE_4 - ACCENT_RING))
                .px(zoomed(cx, SPACE_3))
                .pb(zoomed(cx, SPACE_3))
                .children(
                    ACCENT_ORDER
                        .iter()
                        .map(|&index| swatch(index, chosen == Some(index), cx)),
                ),
        )
        .child(
            div()
                .border_t_1()
                .border_color(theme.border)
                .child(usage(cx)),
        )
        .when(!warnings.is_empty(), |this| {
            this.child(
                div()
                    .v_flex()
                    .px(zoomed(cx, SPACE_4))
                    .pb(zoomed(cx, SPACE_3))
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .text_color(theme.danger)
                    .children(warnings.iter().cloned()),
            )
        })
}

/// As peças reais com a cor escolhida: botão, link, interruptor, caixa,
/// item selecionado e campo em foco.
fn usage(cx: &App) -> Div {
    let theme = cx.theme();
    let small = zoomed(cx, TEXT_BODY);
    let button = div()
        .h_flex()
        .h(zoomed(cx, SETTINGS_CONTROL))
        .gap(zoomed(cx, SPACE_2))
        .px(zoomed(cx, 14.))
        .rounded(px(RADIUS_MD))
        .bg(theme.primary)
        .text_color(theme.primary_foreground)
        .text_size(small)
        .font_semibold()
        .child(Icon::new(IconName::Plus).size(zoomed(cx, 15.)))
        .child(t("settings.usage.button"));
    let check = div()
        .flex()
        .items_center()
        .justify_center()
        .size(zoomed(cx, TASK_CHECKBOX))
        .rounded(px(RADIUS_SM))
        .bg(theme.ring)
        .text_color(theme.background)
        .child(Icon::new(IconName::Check).size(zoomed(cx, 12.)));
    let selected = div()
        .h_flex()
        .h(zoomed(cx, 30.))
        .gap(zoomed(cx, 7.))
        .px(zoomed(cx, SPACE_2P5))
        .rounded(px(RADIUS_MD))
        .bg(theme.accent)
        .text_size(small)
        .font_semibold()
        .child(
            Icon::new(IconName::FileText)
                .size(zoomed(cx, 15.))
                .text_color(theme.ring),
        )
        .child(t("settings.usage.selection"));
    let focus = div()
        .h_flex()
        .w(zoomed(cx, FOCUS_SAMPLE))
        .h(zoomed(cx, SETTINGS_CONTROL))
        .px(zoomed(cx, SPACE_2P5))
        .rounded(px(RADIUS_MD))
        .bg(theme.popover)
        .border_1()
        .border_color(theme.ring)
        .shadow(parts::focus_ring(cx))
        .text_size(small)
        .child(t("settings.usage.focus"));
    div()
        .h_flex()
        .flex_wrap()
        .gap(zoomed(cx, 18.))
        .py(zoomed(cx, 14.))
        .px(zoomed(cx, SPACE_4))
        .child(
            div()
                .w_full()
                .text_size(zoomed(cx, TEXT_CAPTION))
                .text_color(theme.muted_foreground)
                .child(t("settings.accent_usage")),
        )
        .child(button)
        .child(div().text_color(theme.link).child(t("settings.usage.link")))
        .child(switch(true, cx))
        .child(check)
        .child(selected)
        .child(focus)
}

/// A janela em miniatura com o tema e a cor de agora.
pub(super) fn window_preview(cx: &App) -> Div {
    let theme = cx.theme();
    let (muted, soft) = (theme.muted_foreground, theme::found(cx));
    let side = muted.opacity(0.5);
    let text = muted.opacity(0.6);
    div()
        .h_flex()
        .items_start()
        .h(zoomed(cx, APPEARANCE_PREVIEW))
        .overflow_hidden()
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(
            div()
                .v_flex()
                .h_full()
                .w(relative(0.28))
                .flex_none()
                .gap(zoomed(cx, 9.))
                .py(zoomed(cx, SPACE_4))
                .px(zoomed(cx, SPACE_3))
                .bg(theme.sidebar)
                .border_r_1()
                .border_color(theme.border)
                .child(bar(5., 0.7, side, cx))
                .child(bar(5., 0.55, side, cx))
                .child(
                    div()
                        .h_flex()
                        .h(zoomed(cx, 20.))
                        .px(zoomed(cx, SPACE_1P5))
                        .rounded(px(RADIUS_SM))
                        .bg(soft)
                        .child(bar(5., 0.7, theme.link, cx)),
                )
                .child(bar(5., 0.62, side, cx))
                .child(bar(5., 0.48, side, cx)),
        )
        .child(
            div()
                .v_flex()
                .flex_1()
                .h_full()
                .gap(zoomed(cx, SPACE_2P5))
                .py(zoomed(cx, 20.))
                .px(zoomed(cx, 22.))
                .child(bar(8., 0.45, theme.foreground, cx))
                .child(bar(5., 0.92, text, cx))
                .child(bar(5., 0.8, text, cx))
                .child(
                    div()
                        .h_flex()
                        .gap(zoomed(cx, SPACE_2))
                        .mt(zoomed(cx, SPACE_1))
                        .child(
                            div()
                                .h(zoomed(cx, 18.))
                                .w(zoomed(cx, 64.))
                                .rounded_full()
                                .bg(soft)
                                .border_1()
                                .border_color(theme.link.opacity(0.4)),
                        )
                        .child(
                            div()
                                .h(zoomed(cx, 18.))
                                .w(zoomed(cx, 48.))
                                .rounded_full()
                                .border_1()
                                .border_color(theme.input),
                        ),
                )
                .child(bar(5., 0.86, text, cx))
                .child(bar(5., 0.6, text, cx))
                .child(div().flex_1())
                .child(
                    div()
                        .self_end()
                        .h(zoomed(cx, 26.))
                        .w(zoomed(cx, 96.))
                        .rounded(px(RADIUS_MD))
                        .bg(theme.primary),
                ),
        )
}
