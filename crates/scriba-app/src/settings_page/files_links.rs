//! A página "Arquivos e links": opções de `.scriba/config.json`.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::Input;
use gpui_kit::{Entity, SharedString, Styled as _, px};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::model::{Page, Row, Section};
use super::parts;
use crate::app::zoomed;
use crate::i18n::t;
use crate::theme::metrics::{
    RADIUS_MD, SETTINGS_CONTROL, SETTINGS_FIELD, SETTINGS_SELECT, SPACE_2, SPACE_2P5, TEXT_BODY,
};
use crate::workspace::store::{VaultConfig, VaultStore};

/// Pastas excluídas como texto: separadas por vírgula, sem espaços nas pontas.
/// Nome com vírgula só se escreve à mão no `config.json`.
fn excluded_folders_to_text(folders: &[String]) -> String {
    folders.join(", ")
}

fn excluded_folders_from_text(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

const LINK_FORMATS: [(&str, &str); 3] = [
    ("shortest", "settings.link_format.shortest"),
    ("relative", "settings.link_format.relative"),
    ("absolute", "settings.link_format.absolute"),
];

const LINK_STYLES: [(&str, &str); 2] = [
    ("wiki", "settings.link_style.wiki"),
    ("markdown", "settings.link_style.markdown"),
];

const ATTACHMENT_LOCATIONS: [(&str, &str); 4] = [
    ("vault_root", "settings.attachment_location.vault_root"),
    ("folder", "settings.attachment_location.folder"),
    ("note_folder", "settings.attachment_location.note_folder"),
    (
        "note_subfolder",
        "settings.attachment_location.note_subfolder",
    ),
];

const TREE_SORTS: [(&str, &str); 3] = [
    ("name", "settings.tree_sort.name"),
    ("modified", "settings.tree_sort.modified"),
    ("created", "settings.tree_sort.created"),
];

/// O valor de um enum como no `config.json` (`snake_case`).
pub(super) fn enum_value<T: Serialize>(value: &T) -> SharedString {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => text.into(),
        _ => SharedString::default(),
    }
}

pub(super) fn enum_from_value<T: DeserializeOwned>(value: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned())).ok()
}

/// Um seletor ligado a um enum de `.scriba/config.json`.
fn enum_row<T: Serialize + DeserializeOwned + Copy + 'static>(
    key: &'static str,
    help: &'static str,
    store: &Entity<VaultStore>,
    choices: &'static [(&'static str, &'static str)],
    get: fn(&VaultConfig) -> T,
    set: fn(&mut VaultConfig, T),
) -> Row {
    let store = store.clone();
    Row::option(key, Some(help), move |_, cx| {
        let current = enum_value(&get(store.read(cx).config()));
        parts::select(
            key,
            SETTINGS_SELECT,
            super::options(choices),
            current,
            move |value, cx| {
                let Some(choice) = enum_from_value(&value) else {
                    return;
                };
                store.update(cx, |store, cx| {
                    store.update_config(|config| set(config, choice), cx)
                });
            },
            cx,
        )
    })
}

/// Um campo de texto de 300 px de `.scriba/config.json`; `shown` dá o texto a
/// mostrar a partir da configuração e `typed` recebe o digitado.
fn text_row(
    key: &'static str,
    help: &'static str,
    store: &Entity<VaultStore>,
    shown: impl Fn(&VaultConfig) -> String + 'static,
    typed: impl Fn(&mut VaultConfig, &str) + 'static,
) -> Row {
    let store = store.clone();
    let typed = Rc::new(typed);
    Row::option(key, Some(help), move |window, cx| {
        let value: SharedString = shown(store.read(cx).config()).into();
        let (write, typed) = (store.clone(), typed.clone());
        let state = parts::text_state(
            key,
            value,
            SharedString::default(),
            move |value, cx| {
                write.update(cx, |store, cx| {
                    store.update_config(|config| typed(config, &value), cx)
                });
            },
            window,
            cx,
        );
        gpui_kit::Styled::h(Input::new(&state), zoomed(cx, SETTINGS_CONTROL))
            .w(zoomed(cx, SETTINGS_FIELD))
            .px(zoomed(cx, SPACE_2P5))
            .gap(zoomed(cx, SPACE_2))
            .rounded(px(RADIUS_MD))
            .bg(cx.theme().popover)
            .text_size(zoomed(cx, TEXT_BODY))
    })
}

/// O texto do campo: o digitado enquanto ainda vale a lista guardada.
fn excluded_folders_shown(typed: &str, stored: &[String]) -> String {
    if excluded_folders_from_text(typed) == stored {
        typed.to_owned()
    } else {
        excluded_folders_to_text(stored)
    }
}

/// As pastas excluídas. `typed` guarda o texto como foi digitado: o campo o
/// relê a cada quadro, e reescrevê-lo pela lista comeria a vírgula e o espaço.
fn excluded_row(store: &Entity<VaultStore>, typed: &Rc<RefCell<String>>) -> Row {
    let (shown, kept) = (typed.clone(), typed.clone());
    text_row(
        "settings.excluded_folders",
        "settings.excluded_folders.help",
        store,
        move |config| excluded_folders_shown(&shown.borrow(), &config.excluded_folders),
        move |config, value| {
            *kept.borrow_mut() = value.to_owned();
            config.excluded_folders = excluded_folders_from_text(value);
        },
    )
}

pub(super) fn page(store: &Entity<VaultStore>, typed: &Rc<RefCell<String>>) -> Page {
    let rows = vec![
        enum_row(
            "settings.link_format",
            "settings.link_format.help",
            store,
            &LINK_FORMATS,
            |c| c.link_format,
            |c, v| c.link_format = v,
        ),
        enum_row(
            "settings.link_style",
            "settings.link_style.help",
            store,
            &LINK_STYLES,
            |c| c.link_style,
            |c, v| c.link_style = v,
        ),
        enum_row(
            "settings.attachment_location",
            "settings.attachment_location.help",
            store,
            &ATTACHMENT_LOCATIONS,
            |c| c.attachment_location,
            |c, v| c.attachment_location = v,
        ),
        text_row(
            "settings.attachment_folder",
            "settings.attachment_folder.help",
            store,
            |c| c.attachment_folder.clone(),
            |c, v| c.attachment_folder = v.to_owned(),
        ),
        excluded_row(store, typed),
        enum_row(
            "settings.tree_sort",
            "settings.tree_sort.help",
            store,
            &TREE_SORTS,
            |c| c.tree_sort,
            |c, v| c.tree_sort = v,
        ),
    ];
    Page::new(
        "settings.files_links",
        IconName::Link,
        vec![Section::card("settings.files_links.group", rows)],
    )
    .lead(|_, cx| parts::help(t("settings.files_links.help"), cx).mt(zoomed(cx, SPACE_2)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_folders_text_round_trips() {
        let folders = vec!["Arquivo".to_owned(), "Notas/Velhas".to_owned()];
        let text = excluded_folders_to_text(&folders);
        assert_eq!(text, "Arquivo, Notas/Velhas");
        assert_eq!(excluded_folders_from_text(&text), folders);
        assert_eq!(excluded_folders_from_text(" a ,, b ,"), ["a", "b"]);
        assert!(excluded_folders_from_text("  ").is_empty());
    }

    /// Cada valor do dropdown tem de ser um nome do enum no `config.json`.
    fn assert_round_trips<T: Serialize + DeserializeOwned>(choices: &[(&str, &str)]) {
        for (value, _) in choices {
            let parsed = enum_from_value::<T>(value).unwrap_or_else(|| panic!("{value}"));
            assert_eq!(enum_value(&parsed), *value);
        }
    }

    #[test]
    fn enum_values_match_the_config_keys() {
        use scriba_core::links::{LinkFormat, LinkStyle};
        use scriba_core::vault::{AttachmentLocation, TreeSort};
        assert_round_trips::<LinkFormat>(&LINK_FORMATS);
        assert_round_trips::<LinkStyle>(&LINK_STYLES);
        assert_round_trips::<AttachmentLocation>(&ATTACHMENT_LOCATIONS);
        assert_round_trips::<TreeSort>(&TREE_SORTS);
    }

    /// Todo valor do enum aparece no dropdown. O `match` sem curinga quebra a
    /// compilação quando o enum ganha uma variante, e a contagem pega o esquecimento.
    #[test]
    fn dropdowns_list_every_variant() {
        use scriba_core::links::{LinkFormat, LinkStyle};
        use scriba_core::vault::{AttachmentLocation, TreeSort};
        let covered = |choices: &[(&str, &str)], value: SharedString| {
            assert!(choices.iter().any(|(name, _)| value == *name), "{value}");
        };
        for location in [
            AttachmentLocation::VaultRoot,
            AttachmentLocation::Folder,
            AttachmentLocation::NoteFolder,
            AttachmentLocation::NoteSubfolder,
        ] {
            match location {
                AttachmentLocation::VaultRoot
                | AttachmentLocation::Folder
                | AttachmentLocation::NoteFolder
                | AttachmentLocation::NoteSubfolder => {}
            }
            covered(&ATTACHMENT_LOCATIONS, enum_value(&location));
        }
        for format in [
            LinkFormat::Shortest,
            LinkFormat::Relative,
            LinkFormat::Absolute,
        ] {
            covered(&LINK_FORMATS, enum_value(&format));
        }
        for style in [LinkStyle::Wiki, LinkStyle::Markdown] {
            covered(&LINK_STYLES, enum_value(&style));
        }
        for sort in [TreeSort::Name, TreeSort::Modified, TreeSort::Created] {
            covered(&TREE_SORTS, enum_value(&sort));
        }
    }

    #[test]
    fn typing_excluded_folders_keeps_commas_and_spaces() {
        let mut typed = String::new();
        for ch in "A, B".chars() {
            typed.push(ch);
            let stored = excluded_folders_from_text(&typed);
            assert_eq!(excluded_folders_shown(&typed, &stored), typed);
        }
        assert_eq!(excluded_folders_from_text(&typed), ["A", "B"]);
    }
}
