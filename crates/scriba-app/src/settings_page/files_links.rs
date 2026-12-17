//! O grupo "Arquivos e links": opções de `.scriba/config.json`.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use gpui_kit::{App, Entity, SharedString};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::search::searchable;
use super::vault::vault_field;
use crate::i18n::t;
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

/// Um dropdown ligado a um enum de `.scriba/config.json`.
fn enum_dropdown<T: Serialize + DeserializeOwned + Copy + 'static>(
    title_key: &str,
    help_key: &str,
    store: &Entity<VaultStore>,
    choices: &[(&'static str, &str)],
    get: fn(&VaultConfig) -> T,
    set: fn(&mut VaultConfig, T),
) -> SettingItem {
    let (read, write) = (store.clone(), store.clone());
    searchable(
        SettingItem::new(
            t(title_key),
            SettingField::dropdown(
                super::options(choices),
                move |cx: &App| enum_value(&get(read.read(cx).config())),
                move |value: SharedString, cx: &mut App| {
                    let Some(choice) = enum_from_value(&value) else {
                        return;
                    };
                    write.update(cx, |store, cx| {
                        store.update_config(|config| set(config, choice), cx);
                    });
                },
            ),
        )
        .description(t(help_key)),
        title_key,
        Some(help_key),
    )
}

/// O texto do campo: o digitado enquanto ainda vale a lista guardada.
fn excluded_folders_shown(typed: &str, stored: &[String]) -> String {
    if excluded_folders_from_text(typed) == stored {
        typed.to_owned()
    } else {
        excluded_folders_to_text(stored)
    }
}

/// O campo das pastas excluídas. `typed` guarda o texto como foi digitado: o campo
/// o relê a cada quadro, e reescrevê-lo pela lista comeria a vírgula e o espaço.
fn excluded_folders_field(store: &Entity<VaultStore>, typed: &Rc<RefCell<String>>) -> SettingItem {
    let (read, write) = (store.clone(), store.clone());
    let (shown, kept) = (typed.clone(), typed.clone());
    searchable(
        SettingItem::new(
            t("settings.excluded_folders"),
            SettingField::input(
                move |cx: &App| {
                    let folders = &read.read(cx).config().excluded_folders;
                    excluded_folders_shown(&shown.borrow(), folders).into()
                },
                move |value: SharedString, cx: &mut App| {
                    *kept.borrow_mut() = value.to_string();
                    write.update(cx, |store, cx| {
                        store.update_config(
                            |config| config.excluded_folders = excluded_folders_from_text(&value),
                            cx,
                        );
                    });
                },
            ),
        )
        .description(t("settings.excluded_folders.help")),
        "settings.excluded_folders",
        Some("settings.excluded_folders.help"),
    )
}

fn files_links_group(store: &Entity<VaultStore>, typed: &Rc<RefCell<String>>) -> SettingGroup {
    SettingGroup::new()
        .item(enum_dropdown(
            "settings.link_format",
            "settings.link_format.help",
            store,
            &LINK_FORMATS,
            |config| config.link_format,
            |config, value| config.link_format = value,
        ))
        .item(enum_dropdown(
            "settings.link_style",
            "settings.link_style.help",
            store,
            &LINK_STYLES,
            |config| config.link_style,
            |config, value| config.link_style = value,
        ))
        .item(enum_dropdown(
            "settings.attachment_location",
            "settings.attachment_location.help",
            store,
            &ATTACHMENT_LOCATIONS,
            |config| config.attachment_location,
            |config, value| config.attachment_location = value,
        ))
        .item(vault_field(
            "settings.attachment_folder",
            "settings.attachment_folder.help",
            store,
            |config| &config.attachment_folder,
            |config, value| config.attachment_folder = value,
        ))
        .item(excluded_folders_field(store, typed))
        .item(enum_dropdown(
            "settings.tree_sort",
            "settings.tree_sort.help",
            store,
            &TREE_SORTS,
            |config| config.tree_sort,
            |config, value| config.tree_sort = value,
        ))
}

pub(super) fn files_links_page(
    store: &Entity<VaultStore>,
    typed: &Rc<RefCell<String>>,
) -> SettingPage {
    SettingPage::new(t("settings.files_links"))
        .icon(Icon::new(IconName::Folder))
        .description(t("settings.files_links.help"))
        .resettable(false)
        .group(files_links_group(store, typed))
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
