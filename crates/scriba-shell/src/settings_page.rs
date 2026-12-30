//! A página de configurações, aberta como aba: o menu com a busca à esquerda e
//! a página escolhida, com a coluna de opções e a de resumo.

mod appearance;
mod bars;
mod editor;
mod files;
mod files_links;
mod keyboard;
mod keyboard_view;
mod md_files;
pub mod model;
pub mod parts;
pub(crate) mod plugins;
pub mod registry;
mod shell;
mod theme_cards;
mod update_panel;
pub mod vault_field;

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::app::AppState;
use crate::i18n::t;
use crate::plugins::Registrar;
use crate::settings::LanguageChoice;
use crate::workspace::index::VaultIndex;
use crate::workspace::panels::{Placement, VaultModel, ViewSpec, register_view};
use crate::workspace::store::VaultStore;
use keyboard::KeyboardEditor;
use model::Page;
use plugins::PluginsPage;
use registry::Group;

pub use files::VAULT_CONFIG;

pub fn register(cx: &mut Registrar) {
    register_view(
        cx,
        ViewSpec {
            id: "settings",
            title_key: "view.settings",
            icon: IconName::Settings,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| {
                let vault = Vault {
                    store: context.store.clone(),
                    model: context.vault.clone(),
                    index: context.index.clone(),
                };
                cx.new(|cx| SettingsView::new(vault, window, cx)).into()
            },
        },
    );
}

/// O vault aberto, de onde vêm as opções por vault e o resumo.
#[derive(Clone)]
pub struct Vault {
    store: Entity<VaultStore>,
    model: Entity<VaultModel>,
    index: Entity<VaultIndex>,
}

impl Vault {
    pub fn store(&self) -> &Entity<VaultStore> {
        &self.store
    }

    pub fn model(&self) -> &Entity<VaultModel> {
        &self.model
    }
}

pub struct SettingsView {
    /// A chave do título da página escolhida, vazia antes da primeira escolha.
    /// Não é a posição: desligar um plugin tira páginas do menu.
    page: &'static str,
    search: Entity<InputState>,
    /// Lidas uma vez: listar as fontes do sistema é caro.
    fonts: Rc<Vec<SharedString>>,
    keyboard: Entity<KeyboardEditor>,
    plugins: Entity<PluginsPage>,
    vault: Vault,
    /// O texto digitado nas pastas excluídas, para não reescrevê-lo enquanto se digita.
    excluded_text: Rc<RefCell<String>>,
    /// A vista não tem largura para o menu ao lado da página.
    narrow: bool,
    _subscriptions: [Subscription; 4],
}

impl SettingsView {
    fn new(vault: Vault, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut fonts = cx.text_system().all_font_names();
        // Nomes começados em ponto são internos do sistema.
        fonts.retain(|name| !name.starts_with('.'));
        fonts.sort_by_key(|name| name.to_lowercase());
        fonts.dedup();
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("settings.search_placeholder")));
        let plugins = cx.new(|cx| PluginsPage::new(window, cx));
        Self {
            page: "",
            fonts: Rc::new(fonts.into_iter().map(SharedString::from).collect()),
            keyboard: cx.new(|cx| KeyboardEditor::new(window, cx)),
            _subscriptions: [
                cx.observe_global::<AppState>(|_, cx| cx.notify()),
                cx.observe(&vault.store, |_, _, cx| cx.notify()),
                cx.observe(&plugins, |_, _, cx| cx.notify()),
                cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                }),
            ],
            search,
            plugins,
            vault,
            excluded_text: Rc::default(),
            narrow: false,
        }
    }

    /// Busca como se fosse digitado no campo do menu.
    pub fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        let query = query.to_owned();
        self.search
            .update(cx, |input, cx| input.set_value(query, window, cx));
        cx.notify();
    }

    /// A largura desenhada: a barra lateral e o painel direito também tiram
    /// espaço, então a da janela não serve.
    fn set_narrow(&mut self, narrow: bool, cx: &mut Context<Self>) {
        self.narrow = narrow;
        cx.notify();
    }

    /// Abre a página de índice `page` (a ordem do menu).
    pub fn select(&mut self, page: usize, cx: &mut Context<Self>) {
        if let Some(chosen) = self.pages(cx).get(page) {
            self.page = chosen.title_key;
        }
        cx.notify();
    }

    /// Abre a página cujo título é `title_key`, também com uma busca em curso.
    pub fn show_page(
        &mut self,
        title_key: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.page = title_key;
        self.set_query("", window, cx);
    }

    /// Abre a página Plugins na aba dos que não são do Scriba.
    pub fn show_community_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.plugins
            .update(cx, |plugins, cx| plugins.show_community(true, cx));
        self.show_page(plugins::TITLE, window, cx);
    }

    /// A página à vista: a escolhida, ou a primeira que a busca deixa; `None`
    /// se a busca não acha nada.
    pub fn shown_page(&self, cx: &App) -> Option<usize> {
        let visible = self.visible(cx);
        visible
            .iter()
            .find(|(_, page)| page.title_key == self.page)
            .or(visible.first())
            .map(|(index, _)| *index)
    }

    fn query(&self, cx: &App) -> SharedString {
        self.search.read(cx).value()
    }

    /// As páginas que a busca deixa, com o índice de cada uma.
    fn visible(&self, cx: &App) -> Vec<(usize, Page)> {
        let query = self.query(cx);
        self.pages(cx)
            .into_iter()
            .enumerate()
            .filter_map(|(index, page)| page.filtered(&query).map(|page| (index, page)))
            .collect()
    }

    /// As da base, que dependem do estado desta vista, e as registradas, na
    /// ordem do menu.
    fn pages(&self, cx: &App) -> Vec<Page> {
        // Vão para a página que as recebe; sem nenhuma à vista, para "Arquivos
        // e links".
        let mut shared = registry::vault_sections(&self.vault, cx);
        let registered: Vec<_> = registry::pages(cx)
            .map(|one| {
                let mut page = (one.build)(&self.vault, cx);
                if one.takes_vault_sections {
                    page.sections.append(&mut shared);
                }
                (one.group, one.order, page)
            })
            .collect();
        let mut links = files_links::page(&self.vault.store, &self.excluded_text);
        links.sections.append(&mut shared);
        let base = [
            (Group::General, 0, appearance::page(&self.fonts, cx)),
            (Group::General, 10, editor::page(&self.fonts)),
            (Group::General, 20, files::page(&self.vault, cx)),
            (Group::Vault, 10, links),
            (
                Group::App,
                0,
                plugins::page(&self.plugins, &self.query(cx), cx),
            ),
            (Group::App, 5, update_panel::page(cx)),
            (Group::App, 10, keyboard::page(&self.keyboard)),
        ];
        let guests = registry::guest_pages(cx)
            .into_iter()
            .map(|page| (Group::Community, 0, page));
        let mut pages: Vec<_> = base.into_iter().chain(registered).chain(guests).collect();
        pages.sort_by_key(|(group, order, _)| (*group, *order));
        pages
            .into_iter()
            .map(|(group, _, page)| page.group(group))
            .collect()
    }
}

fn options(pairs: &[(&'static str, &str)]) -> Vec<(SharedString, SharedString)> {
    pairs
        .iter()
        .map(|(value, key)| (SharedString::from(*value), t(key)))
        .collect()
}

/// As fontes do sistema para escolha; a primeira, vazia, é a padrão.
fn font_choices(fonts: &[SharedString]) -> Vec<(SharedString, SharedString)> {
    std::iter::once((SharedString::default(), t("settings.font_default")))
        .chain(fonts.iter().map(|name| (name.clone(), name.clone())))
        .collect()
}

fn font_value(value: &Option<String>) -> SharedString {
    value.clone().unwrap_or_default().into()
}

fn chosen_font(value: SharedString) -> Option<String> {
    (!value.is_empty()).then(|| value.to_string())
}

fn language_value(choice: LanguageChoice) -> &'static str {
    match choice {
        LanguageChoice::System => "system",
        LanguageChoice::PtBr => "pt-BR",
        LanguageChoice::En => "en",
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut visible = self.visible(cx);
        let at = visible
            .iter()
            .position(|(_, page)| page.title_key == self.page)
            .or((!visible.is_empty()).then_some(0));
        let menu = visible
            .iter()
            .enumerate()
            .map(|(position, (index, page))| shell::Entry {
                index: *index,
                group: page.group,
                title_key: page.title_key,
                icon: page.icon,
                dot: page.dot,
                active: Some(position) == at,
            })
            .collect();
        let page = at.map(|at| visible.swap_remove(at).1);
        if page
            .as_ref()
            .is_some_and(|page| page.title_key == plugins::TITLE)
        {
            plugins::watch_visit(window, cx);
        }
        shell::render(&self.search, menu, page, self.narrow, window, cx)
    }
}
