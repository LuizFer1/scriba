//! A página de configurações, aberta como aba.

mod editor;
mod files_links;
mod keyboard;
mod search;
mod update_panel;
mod vault;

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage, Settings,
    SettingsState,
};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{self, AppState};
use crate::i18n::t;
use crate::settings::{LanguageChoice, ThemeChoice, UI_FONT_SIZE_RANGE, ZOOM_RANGE};
use crate::theme;
use crate::workspace::panels::{Placement, ViewSpec, register_view};
use crate::workspace::store::VaultStore;
use {
    editor::{chosen_font, editor_group, font_value},
    files_links::files_links_page,
    keyboard::KeyboardEditor,
    search::{keywords, searchable},
    update_panel::update_panel,
    vault::vault_page,
};

pub fn register(cx: &mut App) {
    register_view(
        cx,
        ViewSpec {
            id: "settings",
            title_key: "view.settings",
            icon: IconName::Settings,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| {
                let store = context.store.clone();
                cx.new(|cx| SettingsView::new(store, window, cx)).into()
            },
        },
    );
}

pub struct SettingsView {
    /// A busca e a página aberta, para quem queira mexer nelas de fora.
    state: Entity<SettingsState>,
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
    fn new(store: Entity<VaultStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut fonts = cx.text_system().all_font_names();
        // Nomes começados em ponto são internos do sistema.
        fonts.retain(|name| !name.starts_with('.'));
        fonts.sort_by_key(|name| name.to_lowercase());
        fonts.dedup();
        Self {
            state: cx.new(|cx| SettingsState::new(window, cx)),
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

    pub fn state(&self) -> &Entity<SettingsState> {
        &self.state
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
        .child(
            div()
                .h_flex()
                .gap_2()
                .child(div().child(t("settings.accent")))
                .when(theme::file_defines("accent", cx), |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(t("settings.theme_file.defined")),
                    )
                }),
        )
        .child(
            div().h_flex().gap_1().child(default).children(
                theme::ACCENT_PRESETS
                    .iter()
                    .enumerate()
                    .map(|(id, value)| swatch(id, Some(value))),
            ),
        )
}

/// Os avisos do `theme.json` e a ajuda de como voltar ao padrão.
fn theme_file_notes(cx: &mut App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let danger = cx.theme().danger;
    div()
        .v_flex()
        .gap_1()
        .text_xs()
        .children(
            theme::file_warnings(cx)
                .iter()
                .map(|warning| div().text_color(danger).child(warning.clone())),
        )
        .child(div().text_color(muted).child(t("settings.theme_file.help")))
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = SettingGroup::new()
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
            ));

        let appearance = appearance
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
                        self.font_options(),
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
            ));
        let editor = editor_group(self.font_options());

        let files = SettingGroup::new()
            .item(searchable(
                SettingItem::new(
                    t("settings.autosave"),
                    SettingField::switch(
                        |cx| app::settings(cx).autosave,
                        |value, cx| app::update_settings(cx, |s| s.autosave = value),
                    ),
                )
                .description(t("settings.autosave.help")),
                "settings.autosave",
                Some("settings.autosave.help"),
            ))
            .item(searchable(
                SettingItem::new(
                    t("settings.run_in_background"),
                    SettingField::switch(
                        |cx| app::settings(cx).run_in_background,
                        |value, cx| app::update_settings(cx, |s| s.run_in_background = value),
                    ),
                )
                .description(t("settings.run_in_background.help")),
                "settings.run_in_background",
                Some("settings.run_in_background.help"),
            ))
            .item(searchable(
                SettingItem::new(
                    t("settings.start_with_system"),
                    SettingField::switch(
                        |cx| app::settings(cx).start_with_system,
                        |value, cx| app::update_settings(cx, |s| s.start_with_system = value),
                    ),
                )
                .description(t("settings.start_with_system.help")),
                "settings.start_with_system",
                Some("settings.start_with_system.help"),
            ));

        let updates = SettingGroup::new()
            .item(searchable(
                SettingItem::new(
                    t("settings.auto_update"),
                    SettingField::switch(
                        |cx| app::settings(cx).auto_update,
                        |value, cx| app::update_settings(cx, |s| s.auto_update = value),
                    ),
                )
                .description(t("settings.auto_update.help")),
                "settings.auto_update",
                Some("settings.auto_update.help"),
            ))
            .item(
                SettingItem::render(|_, _, cx| update_panel(cx))
                    .keywords(keywords("settings.updates", None)),
            );

        let keyboard = SettingGroup::new()
            .item(
                SettingItem::render(|_, _, _| {
                    div()
                        .id("open-settings-file")
                        .cursor_pointer()
                        .text_sm()
                        .underline()
                        .child(t("settings.keyboard.open_file"))
                        .on_click(|_, _, cx| {
                            if let Some(folder) = app::config_folder(cx) {
                                cx.reveal_path(&folder);
                            }
                        })
                })
                .keywords(keywords("settings.keyboard.open_file", None)),
            )
            .item(
                SettingItem::render({
                    let keyboard = self.keyboard.clone();
                    move |_, _, _| keyboard.clone()
                })
                .keywords(keywords(
                    "settings.keyboard",
                    Some("settings.keyboard.help"),
                )),
            );

        let background = cx.theme().background;
        div().size_full().bg(background).child(
            Settings::new("scriba-settings")
                .state(&self.state)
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
