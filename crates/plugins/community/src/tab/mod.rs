//! A aba Comunidade da página Plugins: a liberação, os instalados e o cartão do
//! escolhido.

mod card;
mod explore;
mod list;
mod log;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::settings_page::SettingsView;
use scriba_shell::settings_page::model::{Page, Row, Section, keywords};
use scriba_shell::settings_page::parts;
use scriba_shell::settings_page::registry::register_plugins_tab;
use scriba_shell::theme::metrics::{
    PLUGIN_OFF_LINE_HEIGHT, SPACE_1P5, SPACE_2P5, SPACE_5, TEXT_BODY, TEXT_HEADING,
};
use scriba_shell::views::host;

use crate::install::pick_folder;
use crate::service::{Community, change, community};

/// Onde o cartão começa, na altura da lista.
const CARD_TOP: f32 = 54.;

/// O que a pessoa olha na aba.
#[derive(Default)]
struct Tab {
    selected: Option<String>,
    /// Se foi escolhido entre os do catálogo.
    explored: bool,
    /// O que se busca no catálogo.
    seeking: SharedString,
    /// Se o registro do escolhido está aberto.
    log: bool,
}

struct Shown(Entity<Tab>);

impl Global for Shown {}

pub(crate) fn register(cx: &mut Registrar) {
    let tab = cx.new(|_| Tab::default());
    cx.set_global(Shown(tab));
    register_plugins_tab(cx, page);
}

fn tab(cx: &App) -> Entity<Tab> {
    cx.global::<Shown>().0.clone()
}

fn select(id: &str, log: bool, cx: &mut App) {
    tab(cx).update(cx, |tab, cx| {
        tab.log = log || tab.log && tab.selected.as_deref() == Some(id);
        tab.selected = Some(id.to_owned());
        tab.explored = false;
        cx.notify();
    });
}

/// Escolhe um plugin do catálogo.
fn explore(id: &str, cx: &mut App) {
    select(id, false, cx);
    tab(cx).update(cx, |tab, _| tab.explored = true);
}

/// Abre a aba no registro de um plugin.
pub(crate) fn show_log(id: &str, cx: &mut App) {
    select(id, true, cx);
    host::with_workspace(cx, |workspace, window, cx| {
        workspace.open_settings(SettingsView::show_community_plugins, window, cx);
    });
}

/// Refaz a página enquanto ela está à vista e algo muda aqui.
fn follow(window: &mut Window, cx: &mut App) {
    struct Following;
    window.use_keyed_state("community-tab", cx, |_, cx| {
        cx.observe(&tab(cx), |_, _, cx| cx.notify()).detach();
        if let Some(community) = community(cx) {
            cx.observe(&community, |_, _, cx| cx.notify()).detach();
        }
        Following
    });
}

fn page(cx: &App) -> Page {
    // O título e o ícone são os da página Plugins.
    let page = |sections| Page::new("settings.plugins", IconName::Blocks, sections);
    let Some(community) = community(cx) else {
        return page(Vec::new());
    };
    let community = community.read(cx);
    if !community.records().allowed {
        let row = Row::new(keywords("community.off", None), |_, cx| closed(cx));
        let closed = Section::bare(None, vec![row]).top(0.);
        return page(vec![closed]).header(|window, cx| {
            follow(window, cx);
            div()
        });
    }
    let selected = chosen(community, cx);
    // Abrir a aba consulta o catálogo; voltar logo depois, não.
    let explored = tab(cx).read(cx).explored;
    let picked = |here: bool| selected.as_deref().filter(|_| here);
    let mut sections = vec![list::section(community, picked(!explored), cx)];
    sections.extend(explore::section(community, picked(explored), cx));
    sections.push(list::stop_section());
    let page = page(sections).header(|window, cx| {
        follow(window, cx);
        cx.defer(|cx| {
            change(cx, |community, cx| community.look_if_old(cx));
        });
        header(cx)
    });
    match selected {
        Some(id) => page.aside(CARD_TOP, move |window, cx| card::card(&id, window, cx)),
        None => page,
    }
}

/// O plugin do cartão: o escolhido, ou o primeiro dos instalados.
fn chosen(community: &Community, cx: &App) -> Option<String> {
    let installed = &community.records().plugins;
    let selected = tab(cx).read(cx).selected.clone();
    let published = |id: &str| explore::offered(community).any(|entry| entry.manifest.id == id);
    let selected = selected.filter(|id| installed.contains_key(id) || published(id));
    selected.or_else(|| installed.keys().next().cloned())
}

fn header(cx: &App) -> Div {
    let label = t("community.install.folder");
    let icon = Some(IconName::FolderOpen);
    let button = parts::button("community-install-folder", label, icon, false, cx)
        .on_click(|_, _, cx| pick_folder(cx));
    div().h_flex().justify_end().child(
        div()
            .debug_selector(|| "community-install-folder".to_owned())
            .child(button),
    )
}

/// Antes da liberação: o que são, o que podem fazer e o botão.
fn closed(cx: &App) -> Div {
    let paragraph = |key| {
        div()
            .text_size(zoomed(cx, TEXT_BODY))
            .line_height(relative(PLUGIN_OFF_LINE_HEIGHT))
            .text_color(cx.theme().secondary_foreground)
            .child(t(key))
    };
    let allow = parts::button("community-allow", t("community.allow"), None, false, cx)
        .primary()
        .text_color(cx.theme().primary_foreground)
        .font_semibold()
        .on_click(|_, _, cx| set_allowed(true, cx));
    let allow = div()
        .debug_selector(|| "community-allow".to_owned())
        .mt(zoomed(cx, SPACE_1P5))
        .child(allow);
    parts::frame(cx)
        .mt(zoomed(cx, SPACE_5))
        .p(zoomed(cx, SPACE_5))
        .items_start()
        .gap(zoomed(cx, SPACE_2P5))
        .child(
            div()
                .text_size(zoomed(cx, TEXT_HEADING))
                .font_semibold()
                .child(t("community.off")),
        )
        .child(paragraph("community.off.about"))
        .child(paragraph("community.off.network"))
        .child(allow)
}

fn set_allowed(allowed: bool, cx: &mut App) {
    change(cx, |community, cx| community.allow(allowed, cx));
}
