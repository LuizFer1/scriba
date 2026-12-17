//! A parte de cor da página Aparência: cartões de tema, cores com nome e a faixa de uso.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::setting::SettingItem;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::search::keywords;
use crate::app;
use crate::i18n::t;
use crate::settings::ThemeChoice;
use crate::theme::{self, metrics::SETTINGS_COLUMN, metrics::TextCaption as _};

const THEMES: [(ThemeChoice, &str); 3] = [
    (ThemeChoice::System, "settings.theme.system"),
    (ThemeChoice::Light, "settings.theme.light"),
    (ThemeChoice::Dark, "settings.theme.dark"),
];

/// Nome e cor de cada amostra, na ordem de `theme::ACCENT_PRESETS`.
const ACCENT_NAMES: [&str; theme::ACCENT_PRESETS.len()] = [
    "settings.accent.orange",
    "settings.accent.blue",
    "settings.accent.violet",
    "settings.accent.teal",
    "settings.accent.green",
    "settings.accent.pink",
];

pub(super) fn theme_item() -> SettingItem {
    SettingItem::render(|_, _, cx| theme_cards(cx))
        .keywords(keywords("settings.theme", Some("settings.theme.help")))
}

pub(super) fn accent_item() -> SettingItem {
    let names = ACCENT_NAMES.iter().flat_map(|key| keywords(key, None));
    SettingItem::render(|_, _, cx| accent_swatches(cx)).keywords(
        keywords("settings.accent", None)
            .into_iter()
            .chain(names)
            .collect::<Vec<_>>(),
    )
}

pub(super) fn usage_item() -> SettingItem {
    SettingItem::render(|_, _, cx| accent_usage(cx))
        .keywords(keywords("settings.accent_usage", None))
}

pub(super) fn notes_item() -> SettingItem {
    SettingItem::render(|_, _, cx| theme_file_notes(cx))
        .keywords(keywords("settings.theme_file.help", None))
}

fn column() -> Div {
    div().v_flex().w_full().max_w(px(SETTINGS_COLUMN)).gap_2()
}

/// Uma metade de miniatura: barra lateral, linhas de texto e uma linha de destaque.
fn half(dark: bool, accent: Hsla, cx: &App) -> Div {
    let colors = theme::preview(dark, cx);
    let line = |width: f32, color: Hsla| div().h(px(4.)).w(px(width)).rounded_full().bg(color);
    div()
        .h_flex()
        .size_full()
        .bg(colors.background)
        .child(
            div()
                .h_full()
                .w(px(18.))
                .bg(colors.sidebar)
                .border_r_1()
                .border_color(colors.border),
        )
        .child(
            div()
                .v_flex()
                .gap_1()
                .p_2()
                .child(line(34., colors.text))
                .child(line(26., colors.muted))
                .child(line(20., accent)),
        )
}

fn miniature(choice: ThemeChoice, cx: &App) -> Div {
    let accent = cx.theme().primary;
    let frame = div().h(px(64.)).w_full().overflow_hidden().rounded(px(4.));
    match choice {
        ThemeChoice::Light => frame.child(half(false, accent, cx)),
        ThemeChoice::Dark => frame.child(half(true, accent, cx)),
        ThemeChoice::System => frame.h_flex().children([
            div().w_1_2().h_full().child(half(false, accent, cx)),
            div().w_1_2().h_full().child(half(true, accent, cx)),
        ]),
    }
}

fn theme_cards(cx: &mut App) -> impl IntoElement + use<> {
    let current = app::settings(cx).appearance.theme;
    let (selected, idle) = (cx.theme().primary, cx.theme().border);
    let cards = THEMES.into_iter().map(|(choice, key)| {
        div()
            .id(key)
            .debug_selector(|| key.to_owned())
            .v_flex()
            .flex_1()
            .gap_2()
            .p_2()
            .rounded(cx.theme().radius)
            .border_2()
            .border_color(if choice == current { selected } else { idle })
            .child(miniature(choice, cx))
            .child(div().text_caption().child(t(key)))
            .on_click(move |_, _, cx| {
                app::update_settings(cx, |settings| settings.appearance.theme = choice);
            })
    });
    column()
        .child(div().child(t("settings.theme")))
        .child(
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(t("settings.theme.help")),
        )
        .child(div().h_flex().gap_3().children(cards))
}

/// As cores com nome e marca de seleção; Laranja é o padrão e vale por `None`.
fn accent_swatches(cx: &mut App) -> impl IntoElement + use<> {
    let current = app::settings(cx).appearance.accent.clone();
    let ring = cx.theme().foreground;
    let defined = theme::file_defines("accent", cx);
    let muted = cx.theme().muted_foreground;
    let swatch = |id: usize, value: &'static str, name: &'static str| {
        let default = id == 0;
        let selected = match current.as_deref() {
            None => default,
            Some(chosen) => chosen == value,
        };
        div()
            .id(("accent", id))
            .debug_selector(move || format!("accent-{id}"))
            .v_flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .size(px(26.))
                    .rounded_full()
                    .border_2()
                    .border_color(if selected { ring } else { transparent_black() })
                    .p(px(2.))
                    .child(
                        div()
                            .size_full()
                            .rounded_full()
                            .bg(theme::swatch(value))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(selected, |this| {
                                let ink = theme::parse_hex(value)
                                    .map_or("#ffffff", theme::readable_foreground);
                                this.child(
                                    Icon::new(IconName::Check)
                                        .size(px(12.))
                                        .text_color(theme::swatch(ink)),
                                )
                            }),
                    ),
            )
            .child(div().text_caption().child(t(name)))
            .on_click(move |_, _, cx| {
                app::update_settings(cx, |settings| {
                    settings.appearance.accent = (!default).then(|| value.to_owned());
                });
            })
    };
    column()
        .child(
            div()
                .h_flex()
                .gap_2()
                .child(div().child(t("settings.accent")))
                .when(defined, |this| {
                    this.child(
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child(t("settings.theme_file.defined")),
                    )
                }),
        )
        .child(
            div().h_flex().gap_3().children(
                theme::ACCENT_PRESETS
                    .iter()
                    .zip(ACCENT_NAMES)
                    .enumerate()
                    .map(|(id, (value, name))| swatch(id, value, name)),
            ),
        )
}

/// Os cinco lugares onde a cor de destaque aparece.
fn accent_usage(cx: &mut App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (link, ring, selection) = (theme.link, theme.ring, theme.selection);
    let caption = |key: &str| div().text_caption().child(t(key));
    let part = |key: &str, sample: AnyElement| {
        div()
            .v_flex()
            .items_start()
            .gap_1()
            .child(sample)
            .child(caption(key))
    };
    column()
        .child(div().child(t("settings.accent_usage")))
        .child(
            div()
                .h_flex()
                .items_end()
                .gap_6()
                .child(part(
                    "settings.usage.button",
                    Button::new("usage-button")
                        .primary()
                        .xsmall()
                        .disabled(true)
                        .label("Aa")
                        .into_any_element(),
                ))
                .child(part(
                    "settings.usage.link",
                    div().text_color(link).child("Aa").into_any_element(),
                ))
                .child(part(
                    "settings.usage.switch",
                    Switch::new("usage-switch")
                        .checked(true)
                        .disabled(true)
                        .into_any_element(),
                ))
                .child(part(
                    "settings.usage.selection",
                    div().px_1().bg(selection).child("Aa").into_any_element(),
                ))
                .child(part(
                    "settings.usage.focus",
                    div()
                        .px_2()
                        .border_2()
                        .border_color(ring)
                        .rounded(px(4.))
                        .child("Aa")
                        .into_any_element(),
                )),
        )
}

/// Os avisos do `theme.json` e a ajuda de como voltar ao padrão.
fn theme_file_notes(cx: &mut App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let danger = cx.theme().danger;
    column()
        .text_caption()
        .children(
            theme::file_warnings(cx)
                .iter()
                .map(|warning| div().text_color(danger).child(warning.clone())),
        )
        .child(div().text_color(muted).child(t("settings.theme_file.help")))
}
