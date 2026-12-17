//! O grupo do vault: opções de `.scriba/config.json`.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Icon;
use gpui_kit::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use gpui_kit::*;
use scriba_core::time::daily_path;

use super::search::searchable;
use crate::i18n::{t, tf};
use crate::theme::metrics::TextCaption as _;
use crate::workspace::daily::now;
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

/// Uma linha de apoio sob um campo, derivada da configuração a cada desenho;
/// sem texto, nada aparece.
fn hint(store: &Entity<VaultStore>, text: fn(&VaultConfig) -> Option<String>) -> SettingItem {
    let store = store.clone();
    SettingItem::render(move |_, _, cx| {
        div()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .children(text(store.read(cx).config()))
    })
}

/// O que acontece com o campo vazio; com valor, nada a explicar.
fn when_empty(value: &str, key: &str) -> Option<String> {
    value.is_empty().then(|| t(key).to_string())
}

/// A nota de hoje como o núcleo a cria, ou o aviso de formato inválido.
fn today_hint(config: &VaultConfig) -> Option<String> {
    let path = daily_path(&config.daily_folder, &config.daily_format, now());
    Some(match path {
        Some(path) => tf("settings.daily_format.today", &[("name", path.as_str())]).to_string(),
        None => t("settings.daily_format.invalid").to_string(),
    })
}

/// Aviso de escopo: estas opções ficam no `config.json` do vault aberto.
fn scope_notice(store: &Entity<VaultStore>) -> SettingItem {
    let store = store.clone();
    SettingItem::render(move |_, _, cx| {
        let name = store
            .read(cx)
            .root()
            .and_then(|root| root.file_name())
            .map(|name| name.to_string_lossy().into_owned());
        div().children(name.map(|name| {
            div()
                .debug_selector(|| "settings-vault-scope".to_owned())
                .text_color(cx.theme().muted_foreground)
                .child(tf(
                    "settings.vault.scope",
                    &[("vault", &name), ("file", ".scriba/config.json")],
                ))
        }))
    })
}

fn vault_group(store: &Entity<VaultStore>) -> SettingGroup {
    SettingGroup::new()
        .item(scope_notice(store))
        .item(vault_field(
            "settings.daily_folder",
            "settings.daily_folder.help",
            store,
            |config| &config.daily_folder,
            |config, value| config.daily_folder = value,
        ))
        .item(hint(store, |config| {
            when_empty(&config.daily_folder, "settings.vault.root")
        }))
        .item(vault_field(
            "settings.daily_format",
            "settings.daily_format.help",
            store,
            |config| &config.daily_format,
            |config, value| config.daily_format = value,
        ))
        .item(hint(store, today_hint))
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
        .item(hint(store, |config| {
            when_empty(&config.daily_template, "settings.vault.none")
        }))
        .item(vault_field(
            "settings.templates_folder",
            "settings.templates_folder.help",
            store,
            |config| &config.templates_folder,
            |config, value| config.templates_folder = value,
        ))
        .item(hint(store, |config| {
            when_empty(&config.templates_folder, "settings.vault.none")
        }))
        .item(vault_field(
            "settings.events_folder",
            "settings.events_folder.help",
            store,
            |config| config.events_folder(),
            VaultConfig::set_events_folder,
        ))
        .item(hint(store, |config| {
            when_empty(config.events_folder(), "settings.vault.root")
        }))
}

pub(super) fn vault_page(store: &Entity<VaultStore>) -> SettingPage {
    SettingPage::new(t("settings.vault"))
        .icon(Icon::new(IconName::CalendarDays))
        .resettable(false)
        .group(vault_group(store))
}
