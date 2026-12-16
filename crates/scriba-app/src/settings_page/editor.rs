//! O grupo "Editor" da página de configurações.

use gpui_kit::SharedString;
use gpui_kit::component::setting::{NumberFieldOptions, SettingField, SettingGroup, SettingItem};

use crate::app;
use crate::i18n::t;
use crate::settings::{FONT_SIZE_RANGE, LINE_HEIGHT_RANGE, LINE_WIDTH_RANGE};

pub(super) fn font_value(value: &Option<String>) -> SharedString {
    value.clone().unwrap_or_default().into()
}

pub(super) fn chosen_font(value: SharedString) -> Option<String> {
    (!value.is_empty()).then(|| value.to_string())
}

pub(super) fn editor_group(fonts: Vec<(SharedString, SharedString)>) -> SettingGroup {
    SettingGroup::new()
        .item(SettingItem::new(
            t("settings.text_font"),
            SettingField::scrollable_dropdown(
                fonts.clone(),
                move |cx| font_value(&app::settings(cx).editor.text_font),
                move |value, cx| {
                    app::update_settings(cx, |s| s.editor.text_font = chosen_font(value));
                },
            ),
        ))
        .item(SettingItem::new(
            t("settings.code_font"),
            SettingField::scrollable_dropdown(
                fonts.clone(),
                move |cx| font_value(&app::settings(cx).editor.code_font),
                move |value, cx| {
                    app::update_settings(cx, |s| s.editor.code_font = chosen_font(value));
                },
            ),
        ))
        .item(SettingItem::new(
            t("settings.font_size"),
            SettingField::number_input(
                NumberFieldOptions {
                    min: f64::from(*FONT_SIZE_RANGE.start()),
                    max: f64::from(*FONT_SIZE_RANGE.end()),
                    step: 1.,
                },
                |cx| f64::from(app::settings(cx).editor.font_size),
                |value, cx| {
                    app::update_settings(cx, |s| s.editor.font_size = value as f32);
                },
            ),
        ))
        .item(SettingItem::new(
            t("settings.line_height"),
            SettingField::number_input(
                NumberFieldOptions {
                    min: f64::from(*LINE_HEIGHT_RANGE.start()),
                    max: f64::from(*LINE_HEIGHT_RANGE.end()),
                    step: 0.1,
                },
                // Uma casa: o passo de 0,1 não deve mostrar 1,7000000476.
                |cx| (f64::from(app::settings(cx).editor.line_height) * 10.).round() / 10.,
                |value, cx| {
                    app::update_settings(cx, |s| s.editor.line_height = value as f32);
                },
            ),
        ))
        .item(
            SettingItem::new(
                t("settings.line_width"),
                SettingField::number_input(
                    NumberFieldOptions {
                        min: f64::from(*LINE_WIDTH_RANGE.start()),
                        max: f64::from(*LINE_WIDTH_RANGE.end()),
                        step: 20.,
                    },
                    |cx| f64::from(app::settings(cx).editor.max_line_width),
                    |value, cx| {
                        app::update_settings(cx, |s| {
                            s.editor.max_line_width = value as f32;
                        });
                    },
                ),
            )
            .description(t("settings.line_width.help")),
        )
        .item(
            SettingItem::new(
                t("settings.hover_preview"),
                SettingField::switch(
                    |cx| app::settings(cx).editor.hover_preview,
                    |value, cx| app::update_settings(cx, |s| s.editor.hover_preview = value),
                ),
            )
            .description(t("settings.hover_preview.help")),
        )
}
