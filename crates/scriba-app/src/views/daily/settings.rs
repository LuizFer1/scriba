//! A página "Diárias e modelos": as opções de `.scriba/config.json`, com a nota
//! de hoje e a formação do nome à direita.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::dates::format_date;
use scriba_core::vault::VaultPath;
use scriba_features::time::daily_path;

use super::{folder_prefix, is_inside};
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::settings_page::model::{Page, Row, Section, keywords};
use crate::settings_page::{VAULT_CONFIG, Vault, parts};
use crate::theme::metrics::{
    CHIP_LINE_HEIGHT, RADIUS_LG, RADIUS_MD, SETTINGS_ASIDE_TOP, SETTINGS_CONTROL, SETTINGS_FIELD,
    SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3, SPACE_4, TEXT_BODY, TEXT_CAPTION, TEXT_SMALL,
};
use crate::workspace::chrome::icon_button;
use crate::workspace::clock::now;
use crate::workspace::store::VaultConfig;

/// Os códigos que o nome da nota diária aceita.
const TOKENS: [&str; 7] = ["YYYY", "YY", "MM", "DD", "HH", "mm", "ss"];

/// Os códigos que `format` usa, na ordem em que aparecem e sem repetir.
fn tokens_in(format: &str) -> Vec<&'static str> {
    let mut found: Vec<(usize, &str)> = Vec::new();
    for token in TOKENS {
        for (at, _) in format.match_indices(token) {
            // "YY" dentro de "YYYY" não conta à parte.
            let covered =
                |(start, used): &(usize, &str)| (*start..start + used.len()).contains(&at);
            if !found.iter().any(covered) {
                found.push((at, token));
            }
        }
    }
    found.sort();
    let mut seen = Vec::new();
    for (_, token) in found {
        if !seen.contains(&token) {
            seen.push(token);
        }
    }
    seen
}

type Get = fn(&VaultConfig) -> &str;
type Set = fn(&mut VaultConfig, String);

/// O que o botão "⋯" do campo oferece.
#[derive(Clone, Copy)]
enum Pick {
    Folder,
    /// Uma nota da pasta de modelos, sem o `.md`.
    Template,
    /// Campo de formato, sem botão.
    None,
}

/// O campo de 300 px de uma opção, com o ícone e o "⋯" que escolhe no vault.
fn field(
    key: &'static str,
    vault: &Vault,
    (get, set): (Get, Set),
    pick: Pick,
    placeholder: Option<&'static str>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let store = vault.store().clone();
    let value: SharedString = get(store.read(cx).config()).to_owned().into();
    let write = store.clone();
    let state = parts::text_state(
        key,
        value,
        placeholder.map(t).unwrap_or_default(),
        move |value, cx| {
            write.update(cx, |store, cx| {
                store.update_config(|config| set(config, value.to_string()), cx);
            });
        },
        window,
        cx,
    );
    let theme = cx.theme();
    let icon = match pick {
        Pick::Folder => Some(IconName::Folder),
        Pick::Template => Some(IconName::FileText),
        Pick::None => None,
    };
    let input = Styled::h(Input::new(&state), zoomed(cx, SETTINGS_CONTROL))
        .w(zoomed(cx, SETTINGS_FIELD))
        .px(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_2))
        .rounded(px(RADIUS_MD))
        .bg(theme.popover)
        .map(|this| match icon {
            Some(icon) => this.text_size(zoomed(cx, TEXT_BODY)).prefix(
                Icon::new(icon)
                    .size(zoomed(cx, 15.))
                    .text_color(theme.muted_foreground),
            ),
            None => this
                .font_family(theme.mono_font_family.clone())
                .text_size(zoomed(cx, TEXT_SMALL)),
        });
    match pick {
        Pick::None => input.into_any_element(),
        _ => input
            .suffix(chooser(key, vault, set, pick, cx))
            .into_any_element(),
    }
}

/// O "⋯": a lista das pastas do vault, ou das notas da pasta de modelos.
fn chooser(key: &'static str, vault: &Vault, set: Set, pick: Pick, cx: &App) -> impl IntoElement {
    use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
    let config = vault.store().read(cx).config();
    let choices: Vec<(String, SharedString)> = match pick {
        Pick::Template => {
            let folder = folder_prefix(&config.templates_folder);
            vault
                .model()
                .read(cx)
                .notes()
                .into_iter()
                .filter(|path| is_inside(path, &folder))
                .map(|path| {
                    let value = path.as_str().trim_end_matches(".md").to_owned();
                    (value.clone(), value.into())
                })
                .collect()
        }
        _ => std::iter::once((String::new(), t("settings.vault.root")))
            .chain(
                vault
                    .model()
                    .read(cx)
                    .folders()
                    .into_iter()
                    .map(|folder: VaultPath| {
                        (
                            folder.as_str().to_owned(),
                            folder.as_str().to_owned().into(),
                        )
                    }),
            )
            .collect(),
    };
    let store = vault.store().clone();
    icon_button(
        SharedString::from(format!("{key}-pick")),
        IconName::Ellipsis,
        22.,
        14.,
        false,
        cx,
    )
    .tooltip(t("settings.vault.pick"))
    .dropdown_menu(move |menu, _, _| {
        let menu = choices.iter().fold(menu, |menu, (value, label)| {
            let (value, store) = (value.clone(), store.clone());
            menu.item(PopupMenuItem::new(label.clone()).on_click(move |_, _, cx| {
                let value = value.clone();
                store.update(cx, |store, cx| {
                    store.update_config(|config| set(config, value), cx)
                });
            }))
        });
        menu.scrollable(true)
    })
}

fn field_row(
    key: &'static str,
    help: &'static str,
    vault: &Vault,
    access: (Get, Set),
    pick: Pick,
    placeholder: Option<&'static str>,
) -> Row {
    let vault = vault.clone();
    Row::option(key, Some(help), move |window, cx| {
        field(key, &vault, access, pick, placeholder, window, cx)
    })
}

/// "Hoje vira Diário/Relatorio 15-12-2026.md", ou o aviso de formato inválido.
fn today_help(config: &VaultConfig, cx: &App) -> AnyElement {
    let theme = cx.theme();
    match daily_path(&config.daily_folder, &config.daily_format, now()) {
        Some(path) => div()
            .h_flex()
            .flex_wrap()
            .child(t("settings.daily_format.today"))
            .child(
                div()
                    .pl(zoomed(cx, 4.))
                    .text_color(theme.foreground)
                    .child(path.as_str().to_owned()),
            )
            .into_any_element(),
        None => div()
            .text_color(theme.warning)
            .child(t("settings.daily_format.invalid"))
            .into_any_element(),
    }
}

/// O nome da nota diária, com os códigos aceitos como etiquetas embaixo.
fn name_row(vault: &Vault) -> Row {
    let vault = vault.clone();
    let words = keywords(
        "settings.daily_format",
        Some("settings.daily_format.accepts"),
    );
    Row::new(words, move |window, cx| {
        let access: (Get, Set) = (|c| &c.daily_format, |c, v| c.daily_format = v);
        let control = field(
            "settings.daily_format",
            &vault,
            access,
            Pick::None,
            None,
            window,
            cx,
        );
        let help = parts::help(today_help(vault.store().read(cx).config(), cx), cx);
        let theme = cx.theme();
        let tag = |token: &str| {
            parts::mono(token.to_owned(), TEXT_CAPTION, cx)
                .px(zoomed(cx, 5.))
                .py(px(1.))
                .rounded(px(4.))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .text_color(theme.secondary_foreground)
                .line_height(relative(CHIP_LINE_HEIGHT))
        };
        div()
            .v_flex()
            .child(parts::option_row(
                t("settings.daily_format"),
                Some(help.into_any_element()),
                control,
                cx,
            ))
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .gap(zoomed(cx, SPACE_1P5))
                    .px(zoomed(cx, SPACE_4))
                    .pb(zoomed(cx, SPACE_3))
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .text_color(theme.muted_foreground)
                    .child(t("settings.daily_format.accepts"))
                    .children(TOKENS.map(tag))
                    .child(t("settings.daily_format.folders")),
            )
    })
}

/// O aviso de escopo: estas opções ficam no `config.json` do vault aberto.
fn scope(vault: &Vault, cx: &App) -> Option<Div> {
    let name = vault
        .store()
        .read(cx)
        .root()?
        .file_name()?
        .to_string_lossy()
        .into_owned();
    let theme = cx.theme();
    let text = t("settings.vault.scope");
    let (before, rest) = text.split_once("{vault}").unwrap_or((&text, ""));
    let (middle, after) = rest.split_once("{file}").unwrap_or((rest, ""));
    Some(
        div()
            .debug_selector(|| "settings-vault-scope".to_owned())
            .h_flex()
            .gap(zoomed(cx, SPACE_2P5))
            .mt(zoomed(cx, SPACE_4))
            .py(zoomed(cx, SPACE_2P5))
            .px(zoomed(cx, 14.))
            .rounded(px(RADIUS_LG))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .text_size(zoomed(cx, TEXT_BODY))
            .text_color(theme.secondary_foreground)
            .child(
                Icon::new(IconName::Info)
                    .size(zoomed(cx, 16.))
                    .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .flex_1()
                    .child(before.to_owned())
                    .child(
                        div()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child(name),
                    )
                    .child(middle.to_owned())
                    .child(parts::mono(VAULT_CONFIG, TEXT_SMALL, cx))
                    .child(after.to_owned()),
            ),
    )
}

pub(super) fn page(vault: &Vault, _: &App) -> Page {
    let daily = Section::card(
        "settings.group.daily",
        vec![
            field_row(
                "settings.daily_folder",
                "settings.daily_folder.help",
                vault,
                (|c| &c.daily_folder, |c, v| c.daily_folder = v),
                Pick::Folder,
                Some("settings.vault.root"),
            ),
            name_row(vault),
            field_row(
                "settings.daily_template",
                "settings.daily_template.help",
                vault,
                (|c| &c.daily_template, |c, v| c.daily_template = v),
                Pick::Template,
                Some("settings.vault.none"),
            ),
            field_row(
                "settings.date_format",
                "settings.date_format.help",
                vault,
                (|c| &c.date_format, |c, v| c.date_format = v),
                Pick::None,
                None,
            ),
            field_row(
                "settings.time_format",
                "settings.time_format.help",
                vault,
                (|c| &c.time_format, |c, v| c.time_format = v),
                Pick::None,
                None,
            ),
        ],
    );
    let templates = Section::card(
        "settings.group.templates",
        vec![field_row(
            "settings.templates_folder",
            "settings.templates_folder.help",
            vault,
            (|c| &c.templates_folder, |c, v| c.templates_folder = v),
            Pick::Folder,
            Some("settings.vault.root"),
        )],
    );
    let events = Section::card(
        "settings.group.events",
        vec![field_row(
            "settings.events_folder",
            "settings.events_folder.help",
            vault,
            (|c| c.events_folder(), VaultConfig::set_events_folder),
            Pick::Folder,
            Some("settings.vault.root"),
        )],
    );
    let (lead, aside) = (vault.clone(), vault.clone());
    Page::new(
        "settings.vault",
        IconName::CalendarDays,
        vec![daily, templates, events],
    )
    .lead(move |_, cx| div().children(scope(&lead, cx)))
    .aside(SETTINGS_ASIDE_TOP, move |_, cx| today(&aside, cx))
}

/// Uma pasta como na árvore: `Diário/`, ou a raiz do vault.
fn folder_label(folder: &str) -> Option<String> {
    let folder = folder.trim().trim_matches(['/', '\\']);
    (!folder.is_empty()).then(|| format!("{folder}/"))
}

/// A nota de hoje na árvore do vault e como o nome dela se forma.
fn today(vault: &Vault, cx: &App) -> Div {
    let config = vault.store().read(cx).config().clone();
    let theme = cx.theme();
    let when = now();
    let path = daily_path(&config.daily_folder, &config.daily_format, when);
    let line = |depth: f32, text: String, color: Hsla, mono: bool| {
        let line = if mono {
            parts::mono(text, TEXT_SMALL, cx)
        } else {
            div().child(text)
        };
        line.pl(zoomed(cx, SPACE_4 * depth)).text_color(color)
    };
    let mut tree = vec![line(
        0.,
        t("settings.vault.name").to_string(),
        theme.muted_foreground,
        false,
    )];
    if let Some(path) = &path {
        let depth = match path.parent() {
            Some(parent) => {
                tree.push(line(
                    1.,
                    format!("{}/", parent.as_str()),
                    theme.secondary_foreground,
                    false,
                ));
                2.
            }
            None => 1.,
        };
        tree.push(line(depth, path.name().to_owned(), theme.foreground, true));
    }
    let template = config.daily_template.trim().to_owned();
    if let Some(folder) = folder_label(&config.templates_folder) {
        tree.push(line(1., folder, theme.secondary_foreground, false));
        if let Some(name) = template.rsplit('/').next().filter(|name| !name.is_empty()) {
            tree.push(line(2., format!("{name}.md"), theme.muted_foreground, true));
        }
    }
    if let Some(folder) = folder_label(config.events_folder()) {
        tree.push(line(1., folder, theme.secondary_foreground, false));
    }
    let format = if config.daily_format.trim().is_empty() {
        "YYYY-MM-DD"
    } else {
        config.daily_format.trim()
    };
    let mut rows: Vec<(AnyElement, AnyElement)> = tokens_in(format)
        .into_iter()
        .map(|token| {
            (
                parts::chip(token, cx).into_any_element(),
                div().child(format_date(token, when)).into_any_element(),
            )
        })
        .collect();
    rows.push((
        div().child(t("settings.daily.result")).into_any_element(),
        parts::mono(format_date(format, when), TEXT_SMALL, cx).into_any_element(),
    ));
    let note = match template.is_empty() {
        true => t("settings.daily.blank"),
        false => tf("settings.daily.from_template", &[("template", &template)]),
    };
    div()
        .v_flex()
        .gap(zoomed(cx, SPACE_2))
        .child(parts::aside_title(t("settings.daily.today"), cx))
        .child(
            div()
                .v_flex()
                .gap(zoomed(cx, SPACE_1P5))
                .p(zoomed(cx, SPACE_4))
                .rounded(px(RADIUS_LG))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .text_size(zoomed(cx, TEXT_BODY))
                .children(tree),
        )
        .child(parts::summary(Some(t("settings.daily.name")), rows, cx))
        .child(parts::caption(note, cx))
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
