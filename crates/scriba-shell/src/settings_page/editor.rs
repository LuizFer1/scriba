//! A página "Editor": fontes, tamanho e espaçamento, escrita e modos, com a
//! prévia ao vivo de um trecho de nota à direita.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde::{Serialize, de::DeserializeOwned};

use super::appearance::pixels;
use super::files_links::{enum_from_value, enum_value};
use super::model::{Page, Row, Section};
use super::{chosen_font, font_choices, font_value, options, parts};
use crate::app::{self, zoomed};
use crate::i18n::{t, tf};
use crate::settings::{
    DefaultMode, EditorAppearance, FONT_SIZE_RANGE, INDENT_SIZE_RANGE, IndentWith,
    LINE_HEIGHT_RANGE, LINE_WIDTH_RANGE, PropertiesView,
};
use crate::theme::metrics::{
    FINE_BORDER, H2_TEXT, PREVIEW_TASK_LIFT, RADIUS_LG, RADIUS_SM, SETTINGS_ASIDE_TOP,
    SETTINGS_SELECT, SPACE_2, SPACE_2P5, SPACE_6, TASK_CHECKBOX, TEXT_CAPTION,
};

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

/// Um seletor ligado a um enum de `editor` em `settings.json`.
fn enum_row<T: Serialize + DeserializeOwned + Copy + 'static>(
    key: &'static str,
    help: &'static str,
    choices: &'static [(&'static str, &'static str)],
    get: fn(&EditorAppearance) -> T,
    set: fn(&mut EditorAppearance, T),
) -> Row {
    Row::option(key, Some(help), move |_, cx| {
        let current = enum_value(&get(&app::settings(cx).editor));
        parts::select(
            key,
            SETTINGS_SELECT,
            options(choices),
            current,
            move |value, cx| {
                if let Some(choice) = enum_from_value(&value) {
                    app::update_settings(cx, |s| set(&mut s.editor, choice));
                }
            },
            cx,
        )
    })
}

fn switch_row(
    key: &'static str,
    help: &'static str,
    get: fn(&EditorAppearance) -> bool,
    set: fn(&mut EditorAppearance, bool),
) -> Row {
    Row::option(key, Some(help), move |_, cx| {
        let on = get(&app::settings(cx).editor);
        parts::toggle(
            key,
            on,
            move |value, cx| {
                app::update_settings(cx, |s| set(&mut s.editor, value));
            },
            cx,
        )
    })
}

/// Um passo de `step` num número de `editor`, preso ao intervalo.
fn step_row(
    key: &'static str,
    help: Option<&'static str>,
    shown: fn(&EditorAppearance) -> SharedString,
    change: fn(&mut EditorAppearance, i8),
) -> Row {
    Row::option(key, help, move |_, cx| {
        let value = shown(&app::settings(cx).editor);
        parts::stepper(
            key,
            value,
            move |by, cx| {
                app::update_settings(cx, |s| change(&mut s.editor, by));
            },
            cx,
        )
    })
}

fn font_row(
    key: &'static str,
    help: &'static str,
    fonts: &Rc<Vec<SharedString>>,
    get: fn(&EditorAppearance) -> &Option<String>,
    set: fn(&mut EditorAppearance, Option<String>),
) -> Row {
    let fonts = fonts.clone();
    Row::option(key, Some(help), move |_, cx| {
        let current = font_value(get(&app::settings(cx).editor));
        parts::select(
            key,
            SETTINGS_SELECT,
            font_choices(&fonts),
            current,
            move |value, cx| {
                app::update_settings(cx, |s| set(&mut s.editor, chosen_font(value)));
            },
            cx,
        )
    })
}

/// A altura da linha com uma casa e a vírgula do idioma ("1,6").
fn line_height(value: f32) -> SharedString {
    let text = format!("{:.1}", (value * 10.).round() / 10.);
    text.replace('.', &t("settings.decimal_separator")).into()
}

fn clamp(value: f32, range: &std::ops::RangeInclusive<f32>) -> f32 {
    value.clamp(*range.start(), *range.end())
}

pub(super) fn page(fonts: &Rc<Vec<SharedString>>) -> Page {
    let fonts_section = Section::card(
        "settings.group.fonts",
        vec![
            font_row(
                "settings.text_font",
                "settings.text_font.help",
                fonts,
                |e| &e.text_font,
                |e, v| e.text_font = v,
            ),
            font_row(
                "settings.code_font",
                "settings.code_font.help",
                fonts,
                |e| &e.code_font,
                |e, v| e.code_font = v,
            ),
        ],
    );
    let size_section = Section::card(
        "settings.group.spacing",
        vec![
            step_row(
                "settings.font_size",
                None,
                |e| pixels(e.font_size),
                |e, by| {
                    e.font_size = clamp(e.font_size + f32::from(by), &FONT_SIZE_RANGE);
                },
            ),
            step_row(
                "settings.line_height",
                Some("settings.line_height.help"),
                |e| line_height(e.line_height),
                |e, by| {
                    let next = (e.line_height * 10. + f32::from(by)).round() / 10.;
                    e.line_height = clamp(next, &LINE_HEIGHT_RANGE);
                },
            ),
            step_row(
                "settings.line_width",
                Some("settings.line_width.help"),
                |e| pixels(e.max_line_width),
                |e, by| {
                    e.max_line_width =
                        clamp(e.max_line_width + 20. * f32::from(by), &LINE_WIDTH_RANGE);
                },
            ),
        ],
    );
    let writing = Section::card(
        "settings.group.writing",
        vec![
            switch_row(
                "settings.auto_pair",
                "settings.auto_pair.help",
                |e| e.auto_pair,
                |e, v| e.auto_pair = v,
            ),
            switch_row(
                "settings.line_numbers",
                "settings.line_numbers.help",
                |e| e.line_numbers,
                |e, v| e.line_numbers = v,
            ),
            enum_row(
                "settings.indent_with",
                "settings.indent_with.help",
                &INDENT_WITH,
                |e| e.indent_with,
                |e, v: IndentWith| e.indent_with = v,
            ),
            step_row(
                "settings.indent_size",
                Some("settings.indent_size.help"),
                |e| e.indent_size.to_string().into(),
                |e, by| {
                    let next = e.indent_size.saturating_add_signed(i32::from(by));
                    e.indent_size =
                        next.clamp(*INDENT_SIZE_RANGE.start(), *INDENT_SIZE_RANGE.end());
                },
            ),
        ],
    );
    let modes = Section::card(
        "settings.group.modes",
        vec![
            enum_row(
                "settings.default_mode",
                "settings.default_mode.help",
                &DEFAULT_MODES,
                |e| e.default_mode,
                |e, v: DefaultMode| e.default_mode = v,
            ),
            enum_row(
                "settings.properties",
                "settings.properties.help",
                &PROPERTIES_VIEWS,
                |e| e.properties,
                |e, v: PropertiesView| e.properties = v,
            ),
            switch_row(
                "settings.inline_title",
                "settings.inline_title.help",
                |e| e.inline_title,
                |e, v| e.inline_title = v,
            ),
            switch_row(
                "settings.hover_preview",
                "settings.hover_preview.help",
                |e| e.hover_preview,
                |e, v| e.hover_preview = v,
            ),
        ],
    );
    Page::new(
        "settings.editor",
        IconName::FileText,
        vec![fonts_section, size_section, writing, modes],
    )
    .aside(SETTINGS_ASIDE_TOP, |_, cx| aside(cx))
}

/// O parágrafo da prévia, palavra por palavra para quebrar como texto: o
/// link na cor de link e o caminho num chip de código 2 px menor.
fn paragraph(size: Pixels, cx: &App) -> Div {
    const LINK: &str = "\u{1}";
    const CODE: &str = "\u{2}";
    let theme = cx.theme();
    let text = tf("settings.preview.text", &[("link", LINK), ("code", CODE)]);
    let piece = |part: &str| -> AnyElement {
        match part {
            LINK => div()
                .text_color(theme.link)
                .child(t("settings.preview.link"))
                .into_any_element(),
            CODE => div()
                .px(zoomed(cx, 5.))
                .py(px(1.))
                .rounded(px(RADIUS_SM))
                .bg(theme.popover)
                .font_family(theme.mono_font_family.clone())
                .text_size(size - zoomed(cx, 2.))
                .child(t("settings.preview.code"))
                .into_any_element(),
            plain => plain.to_owned().into_any_element(),
        }
    };
    let words = text.split_inclusive(' ').map(|word| {
        let mut parts = Vec::new();
        let mut rest = word;
        while let Some(at) = rest.find([LINK, CODE].map(|mark| mark.chars().next().unwrap())) {
            if at > 0 {
                parts.push(piece(&rest[..at]));
            }
            parts.push(piece(&rest[at..at + 1]));
            rest = &rest[at + 1..];
        }
        if !rest.is_empty() {
            parts.push(piece(rest));
        }
        div()
            .flex()
            .items_center()
            .whitespace_nowrap()
            .children(parts)
    });
    div().flex().flex_wrap().children(words)
}

/// O trecho de nota com a fonte, o tamanho e a altura de linha escolhidos.
fn aside(cx: &App) -> Div {
    let editor = app::settings(cx).editor.clone();
    let theme = cx.theme();
    let family = editor.text_font.clone().map(SharedString::from);
    let size = zoomed(cx, editor.font_size);
    let muted = theme.muted_foreground;
    let line = || div().flex_1().h(px(1.)).bg(theme.input);
    let body = div()
        .v_flex()
        .gap(zoomed(cx, SPACE_2P5))
        .py(zoomed(cx, SPACE_6))
        .px(zoomed(cx, 28.))
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .text_size(size)
        .line_height(relative(editor.line_height))
        .when_some(family, |this, family| this.font_family(family))
        .child(
            div()
                .text_size(zoomed(cx, H2_TEXT))
                .line_height(relative(1.35))
                .font_semibold()
                .child(t("settings.preview.title")),
        )
        .child(paragraph(size, cx))
        .child(
            div()
                .h_flex()
                .items_start()
                .gap(zoomed(cx, SPACE_2P5))
                .child(div().text_color(muted).child("•"))
                .child(div().flex_1().min_w_0().child(t("settings.preview.item"))),
        )
        .child(
            div()
                .h_flex()
                .items_start()
                .gap(zoomed(cx, SPACE_2P5))
                .child(
                    div()
                        .size(zoomed(cx, TASK_CHECKBOX))
                        .flex_none()
                        .rounded(px(RADIUS_SM))
                        .border(zoomed(cx, FINE_BORDER))
                        .border_color(muted),
                )
                // Como no canvas: a caixa no alto da linha e o texto um pouco acima.
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .mt(-zoomed(cx, PREVIEW_TASK_LIFT))
                        .child(t("settings.preview.task")),
                ),
        );
    div()
        .v_flex()
        .gap(zoomed(cx, SPACE_2))
        .child(parts::aside_title(t("settings.preview"), cx))
        .child(body)
        .child(
            div()
                .h_flex()
                .gap(zoomed(cx, SPACE_2))
                .text_size(zoomed(cx, TEXT_CAPTION))
                .text_color(muted)
                .child(line())
                .child(tf(
                    "settings.preview.scale",
                    &[("width", &editor.max_line_width.round().to_string())],
                ))
                .child(line()),
        )
        .child(parts::caption(t("settings.preview.help"), cx))
}
