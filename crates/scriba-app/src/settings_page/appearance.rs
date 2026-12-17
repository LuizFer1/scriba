//! O grupo "Aparência": tema, idioma, zoom e fonte da interface.

use gpui_kit::SharedString;
use gpui_kit::component::setting::{NumberFieldOptions, SettingField, SettingGroup, SettingItem};

use super::search::{keywords, searchable};
use super::{
    accent_swatches, chosen_font, font_value, language_value, options, theme_file_notes,
    theme_value,
};
use crate::app;
use crate::i18n::t;
use crate::settings::{LanguageChoice, ThemeChoice, UI_FONT_SIZE_RANGE, ZOOM_RANGE};

pub(super) fn appearance_group(fonts: Vec<(SharedString, SharedString)>) -> SettingGroup {
    SettingGroup::new()
        .item(searchable(
            SettingItem::new(
                t("settings.theme"),
                SettingField::dropdown(
                    options(&[
                        ("system", "settings.theme.system"),
                        ("light", "settings.theme.light"),
                        ("dark", "settings.theme.dark"),
                    ]),
                    |cx| theme_value(app::settings(cx).appearance.theme).into(),
                    |value, cx| {
                        app::update_settings(cx, |settings| {
                            settings.appearance.theme = match value.as_ref() {
                                "light" => ThemeChoice::Light,
                                "dark" => ThemeChoice::Dark,
                                _ => ThemeChoice::System,
                            };
                        });
                    },
                ),
            )
            .description(t("settings.theme.help")),
            "settings.theme",
            Some("settings.theme.help"),
        ))
        .item(
            SettingItem::render(|_, _, cx| accent_swatches(cx))
                .keywords(keywords("settings.accent", None)),
        )
        .item(
            SettingItem::render(|_, _, cx| theme_file_notes(cx))
                .keywords(keywords("settings.theme_file.help", None)),
        )
        .item(searchable(
            SettingItem::new(
                t("settings.language"),
                SettingField::dropdown(
                    options(&[
                        ("system", "settings.language.system"),
                        ("pt-BR", "settings.language.pt_br"),
                        ("en", "settings.language.en"),
                    ]),
                    |cx| language_value(app::settings(cx).appearance.language).into(),
                    |value, cx| {
                        app::update_settings(cx, |settings| {
                            settings.appearance.language = match value.as_ref() {
                                "pt-BR" => LanguageChoice::PtBr,
                                "en" => LanguageChoice::En,
                                _ => LanguageChoice::System,
                            };
                        });
                    },
                ),
            ),
            "settings.language",
            None,
        ))
        .item(searchable(
            SettingItem::new(
                t("settings.zoom"),
                SettingField::number_input(
                    NumberFieldOptions {
                        min: f64::from(*ZOOM_RANGE.start()) * 100.,
                        max: f64::from(*ZOOM_RANGE.end()) * 100.,
                        step: 10.,
                    },
                    |cx| (f64::from(app::settings(cx).appearance.zoom) * 100.).round(),
                    |value, cx| {
                        app::update_settings(cx, |s| s.appearance.zoom = (value / 100.) as f32);
                    },
                ),
            ),
            "settings.zoom",
            None,
        ))
        .item(searchable(
            SettingItem::new(
                t("settings.ui_font"),
                SettingField::scrollable_dropdown(
                    fonts,
                    move |cx| font_value(&app::settings(cx).appearance.ui_font),
                    move |value, cx| {
                        app::update_settings(cx, |s| s.appearance.ui_font = chosen_font(value));
                    },
                ),
            ),
            "settings.ui_font",
            None,
        ))
        .item(searchable(
            SettingItem::new(
                t("settings.ui_font_size"),
                SettingField::number_input(
                    NumberFieldOptions {
                        min: f64::from(*UI_FONT_SIZE_RANGE.start()),
                        max: f64::from(*UI_FONT_SIZE_RANGE.end()),
                        step: 1.,
                    },
                    |cx| f64::from(app::settings(cx).appearance.ui_font_size),
                    |value, cx| {
                        app::update_settings(cx, |s| s.appearance.ui_font_size = value as f32);
                    },
                ),
            ),
            "settings.ui_font_size",
            None,
        ))
}
