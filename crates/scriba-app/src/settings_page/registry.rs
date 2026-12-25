//! Onde os recursos inscrevem as suas páginas e linhas de configurações.

use std::path::PathBuf;

use gpui_kit::{App, Global};

use super::Vault;
use super::model::{Page, Row};

/// Os grupos do menu, na ordem em que aparecem.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Group {
    General,
    Vault,
    App,
}

impl Group {
    pub(super) const ALL: [Self; 3] = [Self::General, Self::Vault, Self::App];

    /// Chave do título em `locales/`.
    pub(super) fn title_key(self) -> &'static str {
        match self {
            Self::General => "settings.section.general",
            Self::Vault => "settings.section.vault",
            Self::App => "settings.section.app",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SettingsPage {
    pub group: Group,
    /// Posição dentro do grupo.
    pub order: u8,
    pub build: fn(&Vault, &App) -> Page,
}

#[derive(Default)]
struct Registry {
    pages: Vec<SettingsPage>,
    vault_rows: Vec<fn(PathBuf) -> Row>,
}

impl Global for Registry {}

pub(crate) fn register_settings_page(cx: &mut App, page: SettingsPage) {
    cx.default_global::<Registry>().pages.push(page);
}

/// Uma linha na seção do vault aberto, na página "Arquivos".
pub(crate) fn register_vault_row(cx: &mut App, row: fn(PathBuf) -> Row) {
    cx.default_global::<Registry>().vault_rows.push(row);
}

pub(super) fn pages(cx: &App) -> &[SettingsPage] {
    cx.try_global::<Registry>()
        .map_or(&[], |registry| &registry.pages)
}

pub(super) fn vault_rows(cx: &App) -> &[fn(PathBuf) -> Row] {
    cx.try_global::<Registry>()
        .map_or(&[], |registry| &registry.vault_rows)
}
