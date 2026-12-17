//! A página de configurações, aberta como aba.

pub mod agents;
mod appearance;
mod bars;
mod editor;
mod files;
mod files_links;
mod keyboard;
mod search;
mod update_panel;
mod vault;

use crate::theme::metrics::TextCaption as _;
use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::setting::{SettingPage, Settings, SettingsState};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{self, AppState};
use crate::i18n::t;
use crate::settings::{LanguageChoice, ThemeChoice};
use crate::theme;
use crate::workspace::panels::{Placement, ViewSpec, register_view};
use crate::workspace::store::VaultStore;
use {
    appearance::appearance_group,
    bars::bars_group,
    editor::{chosen_font, editor_group, font_value},
    files::files_page,
    files_links::files_links_page,
    keyboard::{KeyboardEditor, keyboard_page},
    update_panel::updates_page,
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
        .text_caption()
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
                            .text_caption()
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
        .text_caption()
        .children(
            theme::file_warnings(cx)
                .iter()
                .map(|warning| div().text_color(danger).child(warning.clone())),
        )
        .child(div().text_color(muted).child(t("settings.theme_file.help")))
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                        .group(appearance_group(self.font_options()))
                        .group(bars_group()),
                )
                .page(
                    SettingPage::new(t("settings.editor"))
                        .icon(Icon::new(IconName::FileText))
                        .resettable(false)
                        .group(editor_group(self.font_options())),
                )
                .page(files_page(agents::open_vault(&self.store, cx)))
                .page(vault_page(&self.store))
                .page(files_links_page(&self.store, &self.excluded_text))
                .page(updates_page())
                .page(keyboard_page(&self.keyboard)),
        )
    }
}
