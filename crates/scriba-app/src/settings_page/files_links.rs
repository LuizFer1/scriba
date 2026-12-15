//! O grupo "Arquivos e links": opções de `.scriba/config.json`.

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use gpui_kit::{App, Entity, SharedString};
use serde::Serialize;
use serde::de::DeserializeOwned;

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

/// O valor de um enum como no `config.json` (`snake_case`).
fn enum_value<T: Serialize>(value: &T) -> SharedString {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => text.into(),
        _ => SharedString::default(),
    }
}

fn enum_from_value<T: DeserializeOwned>(value: &str) -> Option<T> {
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
    .description(t(help_key))
}

fn excluded_folders_field(store: &Entity<VaultStore>) -> SettingItem {
    let (read, write) = (store.clone(), store.clone());
    SettingItem::new(
        t("settings.excluded_folders"),
        SettingField::input(
            move |cx: &App| {
                excluded_folders_to_text(&read.read(cx).config().excluded_folders).into()
            },
            move |value: SharedString, cx: &mut App| {
                write.update(cx, |store, cx| {
                    store.update_config(
                        |config| config.excluded_folders = excluded_folders_from_text(&value),
                        cx,
                    );
                });
            },
        ),
    )
    .description(t("settings.excluded_folders.help"))
}

fn attachment_folder_field(store: &Entity<VaultStore>) -> SettingItem {
    let (read, write) = (store.clone(), store.clone());
    SettingItem::new(
        t("settings.attachment_folder"),
        SettingField::input(
            move |cx: &App| read.read(cx).config().attachment_folder.clone().into(),
            move |value: SharedString, cx: &mut App| {
                write.update(cx, |store, cx| {
                    store.update_config(|c| c.attachment_folder = value.to_string(), cx);
                });
            },
        ),
    )
    .description(t("settings.attachment_folder.help"))
}

fn files_links_group(store: &Entity<VaultStore>) -> SettingGroup {
    SettingGroup::new()
        .item(enum_dropdown(
            "settings.link_format",
            "settings.link_format.help",
            store,
            &[
                ("shortest", "settings.link_format.shortest"),
                ("relative", "settings.link_format.relative"),
                ("absolute", "settings.link_format.absolute"),
            ],
            |config| config.link_format,
            |config, value| config.link_format = value,
        ))
        .item(enum_dropdown(
            "settings.link_style",
            "settings.link_style.help",
            store,
            &[
                ("wiki", "settings.link_style.wiki"),
                ("markdown", "settings.link_style.markdown"),
            ],
            |config| config.link_style,
            |config, value| config.link_style = value,
        ))
        .item(enum_dropdown(
            "settings.attachment_location",
            "settings.attachment_location.help",
            store,
            &[
                ("vault_root", "settings.attachment_location.vault_root"),
                ("folder", "settings.attachment_location.folder"),
                ("note_folder", "settings.attachment_location.note_folder"),
                (
                    "note_subfolder",
                    "settings.attachment_location.note_subfolder",
                ),
            ],
            |config| config.attachment_location,
            |config, value| config.attachment_location = value,
        ))
        .item(attachment_folder_field(store))
        .item(excluded_folders_field(store))
        .item(enum_dropdown(
            "settings.tree_sort",
            "settings.tree_sort.help",
            store,
            &[
                ("name", "settings.tree_sort.name"),
                ("modified", "settings.tree_sort.modified"),
                ("created", "settings.tree_sort.created"),
            ],
            |config| config.tree_sort,
            |config, value| config.tree_sort = value,
        ))
}

pub(super) fn files_links_page(store: &Entity<VaultStore>) -> SettingPage {
    SettingPage::new(t("settings.files"))
        .icon(Icon::new(IconName::Folder))
        .description(t("settings.files.help"))
        .resettable(false)
        .group(files_links_group(store))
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

    #[test]
    fn enum_values_match_the_config_keys() {
        use scriba_core::vault::AttachmentLocation;
        let value = enum_value(&AttachmentLocation::NoteSubfolder);
        assert_eq!(value, "note_subfolder");
        assert_eq!(
            enum_from_value::<AttachmentLocation>("note_subfolder"),
            Some(AttachmentLocation::NoteSubfolder)
        );
    }
}
