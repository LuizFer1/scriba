//! A página "Arquivos": salvamento automático e comportamento do app.

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};

use super::agents::agent_access_group;
use super::md_files::md_files_item;
use super::search::searchable;
use crate::app;
use crate::i18n::t;

pub(super) fn files_page(vault: Option<PathBuf>) -> SettingPage {
    let page = SettingPage::new(t("settings.files"))
        .icon(Icon::new(IconName::Folder))
        .resettable(false)
        .group(save_group())
        .group(background_group());
    match vault {
        Some(root) => page.group(agent_access_group(root)),
        None => page,
    }
}

fn save_group() -> SettingGroup {
    SettingGroup::new()
        .title(t("settings.group.save"))
        .item(searchable(
            SettingItem::new(
                t("settings.autosave"),
                SettingField::switch(
                    |cx| app::settings(cx).autosave,
                    |value, cx| app::update_settings(cx, |s| s.autosave = value),
                ),
            )
            .description(t("settings.autosave.help")),
            "settings.autosave",
            Some("settings.autosave.help"),
        ))
}

fn background_group() -> SettingGroup {
    SettingGroup::new()
        .title(t("settings.group.background"))
        .item(searchable(
            SettingItem::new(
                t("settings.run_in_background"),
                SettingField::switch(
                    |cx| app::settings(cx).run_in_background,
                    |value, cx| app::update_settings(cx, |s| s.run_in_background = value),
                ),
            )
            .description(t("settings.run_in_background.help")),
            "settings.run_in_background",
            Some("settings.run_in_background.help"),
        ))
        .item(searchable(
            SettingItem::new(
                t("settings.start_with_system"),
                SettingField::switch(
                    |cx| app::settings(cx).start_with_system,
                    |value, cx| app::update_settings(cx, |s| s.start_with_system = value),
                ),
            )
            .description(t("settings.start_with_system.help")),
            "settings.start_with_system",
            Some("settings.start_with_system.help"),
        ))
        .item(md_files_item())
}
