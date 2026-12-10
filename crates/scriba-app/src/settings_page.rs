//! A página de configurações, aberta como aba.

use gpui_kit::assets::IconName;
use gpui_kit::component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{self, AppState};
use crate::commands::display_keys;
use crate::commands::shell::Commands;
use crate::i18n::t;
use crate::settings::{
    FONT_SIZE_RANGE, LINE_HEIGHT_RANGE, LINE_WIDTH_RANGE, LanguageChoice, ThemeChoice,
};
use crate::theme;
use crate::workspace::panels::{Placement, ViewSpec, register_view};

pub fn register(cx: &mut App) {
    register_view(
        cx,
        ViewSpec {
            id: "settings",
            title_key: "view.settings",
            icon: IconName::Settings,
            placement: Placement::Main,
            build: |_, _, cx| cx.new(SettingsView::new).into(),
        },
    );
}

struct SettingsView {
    /// Lidas uma vez: listar as fontes do sistema é caro.
    fonts: Vec<SharedString>,
    _subscription: Subscription,
}

impl SettingsView {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut fonts = cx.text_system().all_font_names();
        // Nomes começados em ponto são internos do sistema.
        fonts.retain(|name| !name.starts_with('.'));
        fonts.sort_by_key(|name| name.to_lowercase());
        fonts.dedup();
        Self {
            fonts: fonts.into_iter().map(SharedString::from).collect(),
            _subscription: cx.observe_global::<AppState>(|_, cx| cx.notify()),
        }
    }

    fn font_options(&self) -> Vec<(SharedString, SharedString)> {
        std::iter::once((SharedString::default(), t("settings.font_default")))
            .chain(self.fonts.iter().map(|name| (name.clone(), name.clone())))
            .collect()
    }
}

fn options(pairs: &[(&'static str, &str)]) -> Vec<(SharedString, SharedString)> {
    pairs
        .iter()
        .map(|(value, key)| (SharedString::from(*value), t(key)))
        .collect()
}

fn theme_value(choice: ThemeChoice) -> &'static str {
    match choice {
        ThemeChoice::System => "system",
        ThemeChoice::Light => "light",
        ThemeChoice::Dark => "dark",
    }
}

fn language_value(choice: LanguageChoice) -> &'static str {
    match choice {
        LanguageChoice::System => "system",
        LanguageChoice::PtBr => "pt-BR",
        LanguageChoice::En => "en",
    }
}

/// As amostras de cor de destaque: a padrão do tema e as sugeridas.
fn accent_swatches(cx: &mut App) -> impl IntoElement + use<> {
    let current = app::settings(cx).appearance.accent.clone();
    let ring = cx.theme().foreground;
    let primary = cx.theme().primary;
    let radius = cx.theme().radius;
    let swatch = |id: usize, value: Option<&'static str>| {
        let selected = current.as_deref() == value;
        div()
            .id(("accent", id))
            .size(px(22.))
            .rounded_full()
            .border_2()
            .border_color(if selected { ring } else { transparent_black() })
            .p(px(2.))
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .when_some(value, |this, value| this.bg(theme::swatch(value))),
            )
            .on_click(move |_, _, cx| {
                app::update_settings(cx, |settings| {
                    settings.appearance.accent = value.map(str::to_owned);
                });
            })
    };
    let default = div()
        .id("accent-default")
        .px_2()
        .py_0p5()
        .rounded(radius)
        .border_1()
        .border_color(if current.is_none() { ring } else { primary })
        .text_xs()
        .child(t("settings.accent.default"))
        .on_click(|_, _, cx| {
            app::update_settings(cx, |settings| settings.appearance.accent = None);
        });
    div()
        .h_flex()
        .w_full()
        .justify_between()
        .gap_4()
        .child(div().child(t("settings.accent")))
        .child(
            div().h_flex().gap_1().child(default).children(
                theme::ACCENT_PRESETS
                    .iter()
                    .enumerate()
                    .map(|(id, value)| swatch(id, Some(value))),
            ),
        )
}

fn keyboard_list(cx: &mut App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (muted, border) = (theme.muted_foreground, theme.border);
    let commands = cx.global::<Commands>();
    let rows = commands.registry.iter().map(|command| {
        let keys = commands
            .keymap
            .bindings
            .iter()
            .filter(|binding| binding.command == command.id)
            .map(|binding| display_keys(&binding.keys))
            .collect::<Vec<_>>()
            .join(", ");
        let unbound = keys.is_empty();
        div()
            .h_flex()
            .w_full()
            .justify_between()
            .gap_4()
            .py_1()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .v_flex()
                    .child(t(command.title_key))
                    .child(div().text_xs().text_color(muted).child(command.id)),
            )
            .child(if unbound {
                div().text_color(muted).child(t("settings.keyboard.none"))
            } else {
                div().child(keys)
            })
    });
    div().v_flex().w_full().children(rows)
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = SettingGroup::new()
            .item(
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
            )
            .item(SettingItem::render(|_, _, cx| accent_swatches(cx)))
            .item(SettingItem::new(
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
            ));

        let font =
            |value: &Option<String>| -> SharedString { value.clone().unwrap_or_default().into() };
        let chosen = |value: SharedString| (!value.is_empty()).then(|| value.to_string());
        let editor = SettingGroup::new()
            .item(SettingItem::new(
                t("settings.text_font"),
                SettingField::scrollable_dropdown(
                    self.font_options(),
                    move |cx| font(&app::settings(cx).editor.text_font),
                    move |value, cx| {
                        app::update_settings(cx, |s| s.editor.text_font = chosen(value));
                    },
                ),
            ))
            .item(SettingItem::new(
                t("settings.code_font"),
                SettingField::scrollable_dropdown(
                    self.font_options(),
                    move |cx| font(&app::settings(cx).editor.code_font),
                    move |value, cx| {
                        app::update_settings(cx, |s| s.editor.code_font = chosen(value));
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
            );

        let files = SettingGroup::new()
            .item(
                SettingItem::new(
                    t("settings.autosave"),
                    SettingField::switch(
                        |cx| app::settings(cx).autosave,
                        |value, cx| app::update_settings(cx, |s| s.autosave = value),
                    ),
                )
                .description(t("settings.autosave.help")),
            )
            .item(
                SettingItem::new(
                    t("settings.run_in_background"),
                    SettingField::switch(
                        |cx| app::settings(cx).run_in_background,
                        |value, cx| app::update_settings(cx, |s| s.run_in_background = value),
                    ),
                )
                .description(t("settings.not_yet"))
                .disabled(true),
            )
            .item(
                SettingItem::new(
                    t("settings.start_with_system"),
                    SettingField::switch(
                        |cx| app::settings(cx).start_with_system,
                        |value, cx| app::update_settings(cx, |s| s.start_with_system = value),
                    ),
                )
                .description(t("settings.not_yet"))
                .disabled(true),
            );

        let keyboard = SettingGroup::new()
            .item(SettingItem::render(|_, _, _| {
                div()
                    .id("open-settings-file")
                    .cursor_pointer()
                    .text_sm()
                    .underline()
                    .child(t("settings.keyboard.open_file"))
                    .on_click(|_, _, cx| {
                        if let Some(file) = app::settings_file(cx) {
                            cx.reveal_path(&file);
                        }
                    })
            }))
            .item(SettingItem::render(|_, _, cx| keyboard_list(cx)));

        let background = cx.theme().background;
        div().size_full().bg(background).child(
            Settings::new("scriba-settings")
                .sidebar_width(px(190.))
                .page(
                    SettingPage::new(t("settings.appearance"))
                        .icon(Icon::new(IconName::Palette))
                        .default_open(true)
                        .resettable(false)
                        .group(appearance),
                )
                .page(
                    SettingPage::new(t("settings.editor"))
                        .icon(Icon::new(IconName::FileText))
                        .resettable(false)
                        .group(editor),
                )
                .page(
                    SettingPage::new(t("settings.files"))
                        .icon(Icon::new(IconName::Folder))
                        .resettable(false)
                        .group(files),
                )
                .page(
                    SettingPage::new(t("settings.keyboard"))
                        .icon(Icon::new(IconName::Keyboard))
                        .description(t("settings.keyboard.help"))
                        .resettable(false)
                        .group(keyboard),
                ),
        )
    }
}
