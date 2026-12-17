//! A página de configurações, aberta como aba.

pub mod agents;
mod appearance;
mod bars;
mod editor;
mod files;
mod files_links;
mod keyboard;
mod md_files;
mod search;
mod theme_cards;
mod update_panel;
mod vault;

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::group_box::GroupBoxVariant;
use gpui_kit::component::setting::{SettingPage, SettingSection, Settings, SettingsState};
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::*;

use crate::app::AppState;
use crate::i18n::t;
use crate::settings::LanguageChoice;
use crate::workspace::panels::{Placement, ViewSpec, register_view};
use crate::workspace::store::VaultStore;
use {
    appearance::appearance_groups,
    editor::{chosen_font, editor_groups, font_value},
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

fn language_value(choice: LanguageChoice) -> &'static str {
    match choice {
        LanguageChoice::System => "system",
        LanguageChoice::PtBr => "pt-BR",
        LanguageChoice::En => "en",
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let background = cx.theme().background;
        div().size_full().bg(background).child(
            Settings::new("scriba-settings")
                .state(&self.state)
                .sidebar_width(px(190.))
                .with_group_variant(GroupBoxVariant::Outline)
                .section(
                    SettingSection::new(t("settings.section.general"))
                        .page(
                            SettingPage::new(t("settings.appearance"))
                                .icon(Icon::new(IconName::Palette))
                                .default_open(true)
                                .resettable(false)
                                .groups(appearance_groups(self.font_options())),
                        )
                        .page(
                            SettingPage::new(t("settings.editor"))
                                .icon(Icon::new(IconName::FileText))
                                .resettable(false)
                                .groups(editor_groups(self.font_options())),
                        )
                        .page(files_page(agents::open_vault(&self.store, cx))),
                )
                .section(
                    SettingSection::new(t("settings.section.vault"))
                        .page(vault_page(&self.store))
                        .page(files_links_page(&self.store, &self.excluded_text)),
                )
                .section(
                    SettingSection::new(t("settings.section.app"))
                        .page(updates_page())
                        .page(keyboard_page(&self.keyboard)),
                ),
        )
    }
}
