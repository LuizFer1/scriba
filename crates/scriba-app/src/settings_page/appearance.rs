//! A página "Aparência": tema, cor de destaque, idioma e tamanho, barras e a
//! prévia com o resumo à direita.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;

use super::model::{Page, Row, Section, keywords};
use super::theme_cards::{
    ACCENT_NAMES, THEMES, accent_card, chosen_accent, theme_cards, window_preview,
};
use super::{bars, font_choices, language_value, options, parts};
use crate::app::{self, zoomed};
use crate::i18n::{Lang, t, tf};
use crate::settings::{LanguageChoice, ThemeChoice, UI_FONT_SIZE_RANGE, ZOOM_RANGE};
use crate::theme::metrics::{
    SETTINGS_ASIDE_TOP, SETTINGS_SELECT, SETTINGS_SELECT_WIDE, SPACE_2, TEXT_CAPTION,
};
use crate::theme::{self};

pub(super) fn page(fonts: &Rc<Vec<SharedString>>, cx: &App) -> Page {
    let theme_words = THEMES
        .iter()
        .flat_map(|(_, key, help)| keywords(key, Some(help)))
        .chain(keywords("settings.theme", None))
        .collect();
    let accent_words = ACCENT_NAMES
        .iter()
        .flat_map(|key| keywords(key, None))
        .chain(keywords("settings.accent_usage", None))
        .collect();
    Page::new(
        "settings.appearance",
        IconName::Palette,
        vec![
            Section::bare(
                Some("settings.theme"),
                vec![Row::new(theme_words, |_, cx| theme_cards(cx))],
            ),
            Section::bare(
                Some("settings.accent"),
                vec![Row::new(accent_words, |_, cx| accent_card(cx))],
            )
            .badge(|_, cx| {
                let defined = theme::file_defines("accent", cx);
                div()
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(cx.theme().muted_foreground)
                    .children(defined.then(|| t("settings.theme_file.defined")))
            }),
            Section::card("settings.group.interface", interface_rows(fonts)),
            bars::section(cx),
        ],
    )
    .aside(SETTINGS_ASIDE_TOP, |_, cx| aside(cx))
}

fn interface_rows(fonts: &Rc<Vec<SharedString>>) -> Vec<Row> {
    let fonts = fonts.clone();
    vec![
        Row::option(
            "settings.language",
            Some("settings.language.help"),
            |_, cx| {
                let choices = options(&[
                    ("system", system_language_key()),
                    ("pt-BR", "settings.language.pt_br"),
                    ("en", "settings.language.en"),
                ]);
                let current = language_value(app::settings(cx).appearance.language).into();
                parts::select(
                    "settings-language",
                    SETTINGS_SELECT_WIDE,
                    choices,
                    current,
                    |value, cx| {
                        app::update_settings(cx, |settings| {
                            settings.appearance.language = match value.as_ref() {
                                "pt-BR" => LanguageChoice::PtBr,
                                "en" => LanguageChoice::En,
                                _ => LanguageChoice::System,
                            };
                        });
                    },
                    cx,
                )
            },
        ),
        Row::option("settings.zoom", Some("settings.zoom.help"), |_, cx| {
            let zoom = app::settings(cx).appearance.zoom;
            parts::stepper(
                "settings-zoom",
                percent(zoom),
                |by, cx| {
                    app::update_settings(cx, |s| {
                        let next = (s.appearance.zoom * 10. + f32::from(by)).round() / 10.;
                        s.appearance.zoom = next.clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
                    });
                },
                cx,
            )
        }),
        Row::option(
            "settings.ui_font",
            Some("settings.ui_font.help"),
            move |_, cx| {
                let current = super::font_value(&app::settings(cx).appearance.ui_font);
                parts::select(
                    "settings-ui-font",
                    SETTINGS_SELECT,
                    font_choices(&fonts),
                    current,
                    |value, cx| {
                        app::update_settings(cx, |s| {
                            s.appearance.ui_font = super::chosen_font(value)
                        });
                    },
                    cx,
                )
            },
        ),
        Row::option(
            "settings.ui_font_size",
            Some("settings.ui_font_size.help"),
            |_, cx| {
                let size = app::settings(cx).appearance.ui_font_size;
                parts::stepper(
                    "settings-ui-font-size",
                    pixels(size),
                    |by, cx| {
                        app::update_settings(cx, |s| {
                            let next = s.appearance.ui_font_size + f32::from(by);
                            s.appearance.ui_font_size =
                                next.clamp(*UI_FONT_SIZE_RANGE.start(), *UI_FONT_SIZE_RANGE.end());
                        });
                    },
                    cx,
                )
            },
        ),
    ]
}

/// "Sistema (Português, Brasil)": o nome diz qual idioma o sistema dá.
fn system_language_key() -> &'static str {
    match Lang::system() {
        Lang::En => "settings.language.system_en",
        _ => "settings.language.system_pt_br",
    }
}

fn percent(zoom: f32) -> String {
    format!("{}%", (zoom * 100.).round())
}

pub(super) fn pixels(size: f32) -> SharedString {
    tf("settings.unit.px", &[("value", &size.round().to_string())])
}

/// A prévia da janela, o resumo das escolhas e a nota de que nada reinicia.
fn aside(cx: &App) -> Div {
    let appearance = &app::settings(cx).appearance;
    let mode = if cx.theme().is_dark() {
        "settings.summary.dark_now"
    } else {
        "settings.summary.light_now"
    };
    let theme_value = match appearance.theme {
        ThemeChoice::System => tf("settings.summary.system", &[("mode", &t(mode))]),
        ThemeChoice::Light => t("settings.theme.light"),
        ThemeChoice::Dark => t("settings.theme.dark"),
    };
    let accent = appearance.accent.clone();
    let accent_name = match chosen_accent(cx) {
        Some(index) => t(ACCENT_NAMES[index]),
        None => accent.clone().unwrap_or_default().into(),
    };
    let square = div()
        .size(zoomed(cx, 12.))
        .rounded(px(3.))
        .bg(cx.theme().ring);
    let language = match crate::i18n::language() {
        Lang::En => t("settings.language.en"),
        _ => t("settings.language.pt_br"),
    };
    let value = |text: SharedString| div().child(text).into_any_element();
    div()
        .v_flex()
        .gap(zoomed(cx, SPACE_2))
        .child(parts::aside_title(t("settings.preview"), cx))
        .child(window_preview(cx))
        .child(parts::summary(
            Some(t("settings.summary")),
            [
                (t("settings.theme").into_any_element(), value(theme_value)),
                (
                    t("settings.accent").into_any_element(),
                    div()
                        .h_flex()
                        .gap(zoomed(cx, SPACE_2))
                        .child(square)
                        .child(accent_name)
                        .into_any_element(),
                ),
                (t("settings.language").into_any_element(), value(language)),
                (
                    t("settings.zoom").into_any_element(),
                    value(percent(appearance.zoom).into()),
                ),
            ],
            cx,
        ))
        .child(parts::caption(t("settings.appearance.live"), cx))
}
