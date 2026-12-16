//! A página de configurações, aberta como aba.

mod files_links;
mod keyboard;
mod vault;

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{self, AppState};
use crate::commands::shell::{Commands, RunCommand};
use crate::i18n::{t, tf};
use crate::settings::{
    FONT_SIZE_RANGE, LINE_HEIGHT_RANGE, LINE_WIDTH_RANGE, LanguageChoice, ThemeChoice,
    UI_FONT_SIZE_RANGE, ZOOM_RANGE,
};
use crate::theme;
use crate::update;
use crate::workspace::panels::{Placement, ViewSpec, register_view};
use crate::workspace::store::VaultStore;
use {files_links::files_links_page, keyboard::KeyboardEditor, vault::vault_page};

pub fn register(cx: &mut App) {
    register_view(
        cx,
        ViewSpec {
            id: "settings",
            title_key: "view.settings",
            icon: IconName::Settings,
            placement: Placement::Main,
            rail: false,
            build: |context, _, cx| {
                let store = context.store.clone();
                cx.new(|cx| SettingsView::new(store, cx)).into()
            },
        },
    );
}

struct SettingsView {
    /// Lidas uma vez: listar as fontes do sistema é caro.
    fonts: Vec<SharedString>,
    keyboard: Entity<KeyboardEditor>,
    /// O que é por vault (D21): notas diárias e modelos.
    store: Entity<VaultStore>,
    /// O texto digitado nas pastas excluídas, para não reescrevê-lo enquanto se digita.
    excluded_text: Rc<RefCell<String>>,
    _subscriptions: [Subscription; 2],
}

impl SettingsView {
    fn new(store: Entity<VaultStore>, cx: &mut Context<Self>) -> Self {
        let mut fonts = cx.text_system().all_font_names();
        // Nomes começados em ponto são internos do sistema.
        fonts.retain(|name| !name.starts_with('.'));
        fonts.sort_by_key(|name| name.to_lowercase());
        fonts.dedup();
        Self {
            fonts: fonts.into_iter().map(SharedString::from).collect(),
            keyboard: cx.new(KeyboardEditor::new),
            _subscriptions: [
                cx.observe_global::<AppState>(|_, cx| cx.notify()),
                cx.observe(&store, |_, _, cx| cx.notify()),
            ],
            store,
            excluded_text: Rc::default(),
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

/// A versão instalada, o que a última verificação achou e os botões.
fn update_panel(cx: &mut App) -> impl IntoElement + use<> {
    let status = update::status(cx);
    let button = |id: &'static str, label: &str, command: &'static str| {
        Button::new(id)
            .outline()
            .small()
            .label(t(label))
            .on_click(move |_, window, cx| {
                let generation = cx.global::<Commands>().generation;
                let action = RunCommand {
                    id: command.into(),
                    generation,
                };
                window.dispatch_action(Box::new(action), cx);
            })
    };
    div()
        .h_flex()
        .w_full()
        .justify_between()
        .gap_4()
        .child(
            div()
                .v_flex()
                .child(tf(
                    "update.version",
                    &[("version", &update::version().to_string())],
                ))
                .child(
                    div()
                        .debug_selector(|| "settings-update-status".to_owned())
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(update::describe(&status)),
                ),
        )
        .when(status != update::Status::NotConfigured, |this| {
            this.child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(button("update-check", "update.check_now", "update.check"))
                    .when(matches!(status, update::Status::Ready(_)), |this| {
                        this.child(button("update-restart", "update.restart", "update.restart"))
                    }),
            )
        })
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
        let appearance = appearance
            .item(SettingItem::new(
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
            ))
            .item(SettingItem::new(
                t("settings.ui_font"),
                SettingField::scrollable_dropdown(
                    self.font_options(),
                    move |cx| font(&app::settings(cx).appearance.ui_font),
                    move |value, cx| {
                        app::update_settings(cx, |s| s.appearance.ui_font = chosen(value));
                    },
                ),
            ))
            .item(SettingItem::new(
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
            ));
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
                .description(t("settings.run_in_background.help")),
            )
            .item(
                SettingItem::new(
                    t("settings.start_with_system"),
                    SettingField::switch(
                        |cx| app::settings(cx).start_with_system,
                        |value, cx| app::update_settings(cx, |s| s.start_with_system = value),
                    ),
                )
                .description(t("settings.start_with_system.help")),
            );

        let updates = SettingGroup::new()
            .item(
                SettingItem::new(
                    t("settings.auto_update"),
                    SettingField::switch(
                        |cx| app::settings(cx).auto_update,
                        |value, cx| app::update_settings(cx, |s| s.auto_update = value),
                    ),
                )
                .description(t("settings.auto_update.help")),
            )
            .item(SettingItem::render(|_, _, cx| update_panel(cx)));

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
            .item(SettingItem::render({
                let keyboard = self.keyboard.clone();
                move |_, _, _| keyboard.clone()
            }));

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
                .page(vault_page(&self.store))
                .page(files_links_page(&self.store, &self.excluded_text))
                .page(
                    SettingPage::new(t("settings.updates"))
                        .icon(Icon::new(IconName::Download))
                        .resettable(false)
                        .group(updates),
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
