//! A pasta dos eventos e alarmes novos: opção do vault de quem os cria, o
//! Calendário e os Timers.

use scriba_shell::plugins::Registrar;
use scriba_shell::settings_page::Vault;
use scriba_shell::settings_page::model::Section;
use scriba_shell::settings_page::registry::register_vault_section;
use scriba_shell::settings_page::vault_field::{Pick, field_row};
use scriba_shell::workspace::store::VaultConfig;

pub fn register(cx: &mut Registrar) {
    register_vault_section(cx, section);
}

fn section(vault: &Vault) -> Section {
    Section::card(
        "settings.group.events",
        vec![field_row(
            "settings.events_folder",
            "settings.events_folder.help",
            vault,
            (|c| c.events_folder(), VaultConfig::set_events_folder),
            Pick::Folder,
            Some("settings.vault.root"),
        )],
    )
}
