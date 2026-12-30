//! Os plugins do catálogo: a lista com a busca, e o cartão de quem ainda não foi
//! instalado.

use std::collections::BTreeSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::*;
use scriba_community::catalog::Newer;
use scriba_community::{Manifest, Permission};
use scriba_core::search::fold_text;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::settings_page::model::{Row, Section, keywords};
use scriba_shell::settings_page::parts;
use scriba_shell::theme::metrics::{
    PLUGIN_ROW_GAP, PLUGINS_FILTER_MIN, RADIUS_MD, SETTINGS_MENU_ITEM, SPACE_1P5, SPACE_3, SPACE_4,
    SPACE_5, SPACE_6, TEXT_BODY, TEXT_SMALL,
};
use scriba_shell::workspace::panel_parts::field;

use super::list::{self, Entry, here, words};
use super::{card, tab};
use crate::access;
use crate::catalog::{Readme, install_published};
use crate::icon::icon;
use crate::service::{Community, change, community};

/// A largura do campo de busca.
const SEARCH: f32 = 260.;

type Published = scriba_community::Entry;

/// O que o catálogo oferece: nada que ele mesmo tenha bloqueado.
pub(super) fn offered(community: &Community) -> impl Iterator<Item = &Published> {
    let catalog = community.catalog();
    let entries = catalog.into_iter().flat_map(|it| it.plugins.values());
    entries.filter(move |entry| {
        let manifest = &entry.manifest;
        catalog.is_none_or(|it| it.blocked(&manifest.id, &manifest.version).is_none())
    })
}

/// Nenhuma sem um catálogo para consultar.
pub(super) fn section(community: &Community, selected: Option<&str>, cx: &App) -> Option<Section> {
    if !community.has_catalog() {
        return None;
    }
    let seeking = fold_text(tab(cx).read(cx).seeking.trim());
    let finds = |entry: &Entry| {
        let mut words = entry.words.iter().chain([&entry.from]);
        words.any(|word| fold_text(word).contains(&seeking))
    };
    let mut rows: Vec<Row> = Vec::new();
    if let Some(why) = community.trouble() {
        let known = community.catalog().is_some();
        rows.push(Row::new(title_words(), move |_, cx| {
            trouble(why, known, cx)
        }));
    }
    let published: Vec<_> = offered(community)
        .map(|published| {
            // De quem está instalado, o que a versão instalada alcança.
            let manifest = &published.manifest;
            let installed = community.records().plugins.get(&manifest.id);
            let permissions = installed.map_or(&manifest.permissions, |it| &it.permissions);
            (published, entry(manifest, permissions, cx))
        })
        .filter(|(_, entry)| finds(entry))
        .collect();
    let newer: Vec<_> = community
        .catalog()
        .into_iter()
        .flat_map(|catalog| &catalog.newer)
        .map(|newer| (newer, needs_newer(newer)))
        .filter(|(_, entry)| finds(entry))
        .collect();
    let first = rows.len();
    let last = (first + published.len() + newer.len()).saturating_sub(1);
    for (published, entry) in published {
        let id = published.manifest.id.clone();
        let state = State::of(&id, community);
        let (at, chosen) = (rows.len(), selected == Some(&*id));
        rows.push(Row::new(entry.words.clone(), move |_, cx| {
            let right = state.map(|state| state.draw(&id, cx));
            let selector = format!("community-published-{id}");
            list::rounded(
                list::row(selector, entry, chosen, true, right, cx),
                at,
                last,
            )
            .on_click(move |_, _, cx| super::explore(&id, cx))
        }));
    }
    for (newer, entry) in newer {
        let selector = format!("community-newer-{}", newer.id);
        rows.push(Row::new(entry.words.clone(), move |_, cx| {
            list::row(selector, entry, false, false, None, cx).cursor_default()
        }));
    }
    if rows.is_empty() {
        let (selector, text) = if community.catalog().is_none() {
            ("community-looking", "community.explore.looking")
        } else if seeking.is_empty() {
            ("community-catalog-empty", "community.explore.empty")
        } else {
            ("community-nothing-found", "community.explore.nothing")
        };
        rows.push(Row::new(title_words(), move |_, cx| {
            list::empty(selector, t(text), cx)
        }));
    }
    let section = Section::card("community.explore", rows).badge(search);
    Some(section.note("community.explore.note"))
}

fn title_words() -> Vec<SharedString> {
    keywords("community.explore", None)
}

fn entry(manifest: &Manifest, permissions: &BTreeSet<Permission>, cx: &App) -> Entry {
    Entry {
        name: here(&manifest.name),
        from: manifest.author.clone().into(),
        text: here(&manifest.summary),
        icon: icon(&manifest.icon),
        access: Some(access::labels(permissions, cx)),
        warns: false,
        from_folder: false,
        words: words([&manifest.name, &manifest.summary]),
    }
}

/// Um plugin que este Scriba não roda.
fn needs_newer(newer: &Newer) -> Entry {
    let name = match here(&newer.name) {
        name if name.is_empty() => newer.id.clone().into(),
        name => name,
    };
    Entry {
        name,
        from: newer.author.clone().into(),
        text: t("community.explore.newer"),
        icon: IconName::Puzzle,
        access: None,
        warns: false,
        from_folder: false,
        words: words([&newer.name, &newer.summary]),
    }
}

/// O que se faz com um plugin publicado.
#[derive(Clone, Copy)]
pub(super) enum State {
    Installed,
    Fetching,
    Offered,
}

impl State {
    /// Nenhum quando ele não está instalado e o índice já não serve para isso.
    fn of(id: &str, community: &Community) -> Option<Self> {
        if community.is_fetching(id) {
            Some(Self::Fetching)
        } else if community.records().plugins.contains_key(id) {
            Some(Self::Installed)
        } else {
            community.installs().then_some(Self::Offered)
        }
    }

    fn draw(self, id: &str, cx: &App) -> AnyElement {
        let said = |text| {
            div()
                .h_flex()
                .flex_none()
                .gap(zoomed(cx, SPACE_1P5))
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(cx.theme().muted_foreground)
                .child(t(text))
        };
        match self {
            Self::Installed => {
                let selector = format!("community-has-{id}");
                let check = Icon::new(IconName::Check).size(zoomed(cx, TEXT_BODY));
                div()
                    .debug_selector(move || selector)
                    .h_flex()
                    .flex_none()
                    .gap(zoomed(cx, SPACE_1P5))
                    .text_color(cx.theme().muted_foreground)
                    .child(check)
                    .child(said("community.explore.installed"))
                    .into_any_element()
            }
            Self::Fetching => said("community.explore.installing").into_any_element(),
            Self::Offered => {
                let selector = format!("community-get-{id}");
                install(selector, id, true, cx).into_any_element()
            }
        }
    }
}

fn install(selector: String, id: &str, outline: bool, cx: &App) -> Div {
    let id = id.to_owned();
    let name = SharedString::from(selector.clone());
    let button = parts::button(name, t("community.install.ok"), None, outline, cx).on_click(
        move |_, _, cx| {
            cx.stop_propagation();
            super::explore(&id, cx);
            install_published(&id, cx);
        },
    );
    div()
        .debug_selector(move || selector)
        .flex_none()
        .child(button)
}

/// Por que a lista pode não ser a de agora, ou por que não há lista.
fn trouble(why: String, known: bool, cx: &App) -> Div {
    let text = if known {
        format!("{why} {}", t("community.explore.last"))
    } else {
        why
    };
    let icon = Icon::new(IconName::TriangleAlert)
        .flex_none()
        .size(zoomed(cx, SPACE_4))
        .text_color(cx.theme().warning);
    let again = parts::button(
        "community-look-again",
        t("community.explore.again"),
        None,
        true,
        cx,
    )
    .on_click(|_, _, cx| {
        change(cx, Community::look);
    });
    div()
        .debug_selector(|| "community-catalog-trouble".to_owned())
        .h_flex()
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_3))
        .gap(zoomed(cx, PLUGIN_ROW_GAP))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(zoomed(cx, TEXT_BODY))
                .text_color(cx.theme().secondary_foreground)
                .child(text),
        )
        .child(
            div()
                .debug_selector(|| "community-look-again".to_owned())
                .flex_none()
                .child(again),
        )
}

fn search(window: &mut Window, cx: &mut App) -> Div {
    let seeking = tab(cx).read(cx).seeking.clone();
    let sought = |text: SharedString, cx: &mut App| {
        tab(cx).update(cx, |tab, cx| {
            tab.seeking = text;
            cx.notify();
        });
    };
    let hint = t("community.explore.search");
    let state = parts::text_state("community-search", seeking, hint, sought, window, cx);
    div()
        .debug_selector(|| "community-search".to_owned())
        .flex_1()
        .min_w(zoomed(cx, PLUGINS_FILTER_MIN))
        .max_w(zoomed(cx, SEARCH))
        .ml_auto()
        .font_normal()
        .child(field(&state, IconName::Search, SETTINGS_MENU_ITEM, cx).rounded(px(RADIUS_MD)))
}

/// O cartão de um plugin publicado que não está instalado.
pub(super) fn card(id: &str, window: &mut Window, cx: &mut App) -> Div {
    let Some(community) = community(cx) else {
        return div();
    };
    let community = community.read(cx);
    let entry = community.catalog().and_then(|it| it.plugins.get(id));
    let Some(entry) = entry.cloned() else {
        return div();
    };
    let state = State::of(id, community);
    let readme = match community.readme(&entry.manifest) {
        Some(Readme::Here(text)) => Ok(text.clone()),
        Some(Readme::Failed(why)) => Err(why.clone()),
        Some(Readme::Getting(_)) | None => Err(t("community.loading").to_string()),
    };
    let wanted = id.to_owned();
    cx.defer(move |cx| {
        change(cx, |community, cx| community.get_readme(&wanted, cx));
    });
    let readme = entry.has_readme().then(|| match readme {
        Ok(text) => card::readme_view(id, &text, window, cx),
        Err(why) => parts::frame(cx)
            .p(zoomed(cx, SPACE_5))
            .child(parts::caption(why, cx)),
    });
    let selector = format!("community-card-{id}");
    let action = state.map(|state| match state {
        State::Offered => install("community-card-get".to_owned(), id, true, cx).into_any_element(),
        other => other.draw(id, cx),
    });
    div()
        .v_flex()
        .debug_selector(move || selector)
        .child(card::known(&entry.manifest, None, cx))
        .children(readme.map(|readme| {
            div()
                .v_flex()
                .child(parts::section_title(t("community.readme"), SPACE_6, cx))
                .child(readme)
        }))
        .children(action.map(|action| div().h_flex().mt(zoomed(cx, SPACE_4)).child(action)))
}
