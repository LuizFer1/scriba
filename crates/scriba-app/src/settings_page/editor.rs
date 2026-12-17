//! O grupo "Editor" da página de configurações.

use gpui_kit::component::setting::{NumberFieldOptions, SettingField, SettingGroup, SettingItem};

use super::files_links::{enum_from_value, enum_value};
use super::search::{keywords, searchable};
use crate::app;
use crate::i18n::t;
use crate::settings::{
    DefaultMode, EditorAppearance, FONT_SIZE_RANGE, INDENT_SIZE_RANGE, IndentWith,
    LINE_HEIGHT_RANGE, LINE_WIDTH_RANGE, PropertiesView,
};
use crate::theme::metrics::SETTINGS_COLUMN;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde::{Serialize, de::DeserializeOwned};

const INDENT_WITH: [(&str, &str); 2] = [
    ("tab", "settings.indent_with.tab"),
    ("spaces", "settings.indent_with.spaces"),
];

const DEFAULT_MODES: [(&str, &str); 3] = [
    ("live", "mode.live"),
    ("source", "mode.source"),
    ("reading", "mode.reading"),
];

const PROPERTIES_VIEWS: [(&str, &str); 3] = [
    ("visible", "settings.properties.visible"),
    ("hidden", "settings.properties.hidden"),
    ("source", "settings.properties.source"),
];

/// Um dropdown ligado a um enum de `editor` em `settings.json`.
fn enum_item<T: Serialize + DeserializeOwned + Copy + 'static>(
    title_key: &str,
    choices: &[(&'static str, &str)],
    get: fn(&EditorAppearance) -> T,
    set: fn(&mut EditorAppearance, T),
) -> SettingItem {
    searchable(
        SettingItem::new(
            t(title_key),
            SettingField::dropdown(
                super::options(choices),
                move |cx| enum_value(&get(&app::settings(cx).editor)),
                move |value, cx| {
                    if let Some(choice) = enum_from_value(&value) {
                        app::update_settings(cx, |s| set(&mut s.editor, choice));
                    }
                },
            ),
        ),
        title_key,
        None,
    )
}

fn switch_item(
    title_key: &str,
    get: fn(&EditorAppearance) -> bool,
    set: fn(&mut EditorAppearance, bool),
) -> SettingItem {
    searchable(
        SettingItem::new(
            t(title_key),
            SettingField::switch(
                move |cx| get(&app::settings(cx).editor),
                move |value, cx| app::update_settings(cx, |s| set(&mut s.editor, value)),
            ),
        ),
        title_key,
        None,
    )
}

pub(super) fn font_value(value: &Option<String>) -> SharedString {
    value.clone().unwrap_or_default().into()
}

pub(super) fn chosen_font(value: SharedString) -> Option<String> {
    (!value.is_empty()).then(|| value.to_string())
}

pub(super) fn editor_groups(fonts: Vec<(SharedString, SharedString)>) -> Vec<SettingGroup> {
    vec![text_group(fonts), writing_group()]
}

/// Uma prévia ao vivo com os valores de fonte, altura e largura da linha.
fn preview_item() -> SettingItem {
    SettingItem::render(|_, _, cx| {
        let editor = app::settings(cx).editor.clone();
        let family = editor.text_font.map(SharedString::from);
        div()
            .w_full()
            .max_w(px(SETTINGS_COLUMN.min(editor.max_line_width)))
            .text_size(px(editor.font_size))
            .line_height(relative(editor.line_height))
            .when_some(family, |this, family| this.font_family(family))
            .child(t("settings.preview.text"))
    })
    .keywords(keywords("settings.preview", None))
}

fn text_group(fonts: Vec<(SharedString, SharedString)>) -> SettingGroup {
    SettingGroup::new()
        .title(t("settings.group.text"))
        .item(preview_item())
        .item(searchable(
            SettingItem::new(
                t("settings.text_font"),
                SettingField::scrollable_dropdown(
                    fonts.clone(),
                    move |cx| font_value(&app::settings(cx).editor.text_font),
                    move |value, cx| {
                        app::update_settings(cx, |s| s.editor.text_font = chosen_font(value));
                    },
                ),
            ),
            "settings.text_font",
            None,
        ))
        .item(searchable(
            SettingItem::new(
                t("settings.code_font"),
                SettingField::scrollable_dropdown(
                    fonts.clone(),
                    move |cx| font_value(&app::settings(cx).editor.code_font),
                    move |value, cx| {
                        app::update_settings(cx, |s| s.editor.code_font = chosen_font(value));
                    },
                ),
            ),
            "settings.code_font",
            None,
        ))
        .item(searchable(
            SettingItem::new(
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
            ),
            "settings.font_size",
            None,
        ))
        .item(searchable(
            SettingItem::new(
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
            ),
            "settings.line_height",
            None,
        ))
        .item(searchable(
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
            "settings.line_width",
            Some("settings.line_width.help"),
        ))
        .item(searchable(
            SettingItem::new(
                t("settings.hover_preview"),
                SettingField::switch(
                    |cx| app::settings(cx).editor.hover_preview,
                    |value, cx| app::update_settings(cx, |s| s.editor.hover_preview = value),
                ),
            )
            .description(t("settings.hover_preview.help")),
            "settings.hover_preview",
            Some("settings.hover_preview.help"),
        ))
}

fn writing_group() -> SettingGroup {
    SettingGroup::new()
        .title(t("settings.group.writing"))
        .item(switch_item(
            "settings.line_numbers",
            |e| e.line_numbers,
            |e, value| e.line_numbers = value,
        ))
        .item(switch_item(
            "settings.auto_pair",
            |e| e.auto_pair,
            |e, value| e.auto_pair = value,
        ))
        .item(switch_item(
            "settings.inline_title",
            |e| e.inline_title,
            |e, value| e.inline_title = value,
        ))
        .item(enum_item(
            "settings.indent_with",
            &INDENT_WITH,
            |e| e.indent_with,
            |e, value: IndentWith| e.indent_with = value,
        ))
        .item(searchable(
            SettingItem::new(
                t("settings.indent_size"),
                SettingField::number_input(
                    NumberFieldOptions {
                        min: f64::from(*INDENT_SIZE_RANGE.start()),
                        max: f64::from(*INDENT_SIZE_RANGE.end()),
                        step: 1.,
                    },
                    |cx| f64::from(app::settings(cx).editor.indent_size),
                    |value, cx| app::update_settings(cx, |s| s.editor.indent_size = value as u32),
                ),
            ),
            "settings.indent_size",
            None,
        ))
        .item(enum_item(
            "settings.default_mode",
            &DEFAULT_MODES,
            |e| e.default_mode,
            |e, value: DefaultMode| e.default_mode = value,
        ))
        .item(enum_item(
            "settings.properties",
            &PROPERTIES_VIEWS,
            |e| e.properties,
            |e, value: PropertiesView| e.properties = value,
        ))
}
