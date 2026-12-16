//! O grupo do vault: opções de `.scriba/config.json`.

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use gpui_kit::*;

use super::search::searchable;
use crate::i18n::t;
use crate::workspace::store::{VaultConfig, VaultStore};

/// Um campo de texto de `.scriba/config.json`.
pub(super) fn vault_field(
    title_key: &str,
    help_key: &str,
    store: &Entity<VaultStore>,
    get: fn(&VaultConfig) -> &str,
    set: fn(&mut VaultConfig, String),
) -> SettingItem {
    let (read, write) = (store.clone(), store.clone());
    searchable(
        SettingItem::new(
            t(title_key),
            SettingField::input(
                move |cx: &App| get(read.read(cx).config()).to_owned().into(),
                move |value: SharedString, cx: &mut App| {
                    write.update(cx, |store, cx| {
                        store.update_config(|config| set(config, value.to_string()), cx);
                    });
                },
            ),
        )
        .description(t(help_key)),
        title_key,
        Some(help_key),
    )
}

fn vault_group(store: &Entity<VaultStore>) -> SettingGroup {
    SettingGroup::new()
        .item(vault_field(
            "settings.daily_folder",
            "settings.daily_folder.help",
            store,
            |config| &config.daily_folder,
            |config, value| config.daily_folder = value,
        ))
        .item(vault_field(
            "settings.daily_format",
            "settings.daily_format.help",
            store,
            |config| &config.daily_format,
            |config, value| config.daily_format = value,
        ))
        .item(vault_field(
            "settings.date_format",
            "settings.date_format.help",
            store,
            |config| &config.date_format,
            |config, value| config.date_format = value,
        ))
        .item(vault_field(
            "settings.time_format",
            "settings.time_format.help",
            store,
            |config| &config.time_format,
            |config, value| config.time_format = value,
        ))
        .item(vault_field(
            "settings.daily_template",
            "settings.daily_template.help",
            store,
            |config| &config.daily_template,
            |config, value| config.daily_template = value,
        ))
        .item(vault_field(
            "settings.templates_folder",
            "settings.templates_folder.help",
            store,
            |config| &config.templates_folder,
            |config, value| config.templates_folder = value,
        ))
        .item(vault_field(
            "settings.events_folder",
            "settings.events_folder.help",
            store,
            |config| config.events_folder(),
            VaultConfig::set_events_folder,
        ))
}

pub(super) fn vault_page(store: &Entity<VaultStore>) -> SettingPage {
    SettingPage::new(t("settings.vault"))
        .icon(Icon::new(IconName::CalendarDays))
        .description(t("settings.vault.help"))
        .resettable(false)
        .group(vault_group(store))
}
