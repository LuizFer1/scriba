//! O grupo "Aparência": tema, idioma, zoom e fonte da interface.

use gpui_kit::SharedString;
use gpui_kit::component::setting::{NumberFieldOptions, SettingField, SettingGroup, SettingItem};

use super::bars::bars_group;
use super::search::searchable;
use super::theme_cards::{accent_item, notes_item, theme_item, usage_item};
use super::{chosen_font, font_value, language_value, options};
use crate::app;
use crate::i18n::t;
use crate::settings::{LanguageChoice, UI_FONT_SIZE_RANGE, ZOOM_RANGE};

pub(super) fn appearance_groups(fonts: Vec<(SharedString, SharedString)>) -> Vec<SettingGroup> {
    vec![color_group(), interface_group(fonts), bars_group()]
}

fn color_group() -> SettingGroup {
    SettingGroup::new()
        .title(t("settings.group.theme"))
        .item(theme_item())
        .item(accent_item())
        .item(usage_item())
        .item(notes_item())
}

fn interface_group(fonts: Vec<(SharedString, SharedString)>) -> SettingGroup {
    SettingGroup::new()
        .title(t("settings.group.interface"))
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
