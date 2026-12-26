//! Onde os recursos inscrevem as suas páginas e linhas de configurações.

use std::path::PathBuf;

use gpui_kit::{App, Global};

use super::Vault;
use super::model::{Page, Row};
use crate::plugins::{Registrar, enabled};

/// Os grupos do menu, na ordem em que aparecem.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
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
pub struct SettingsPage {
    pub group: Group,
    /// Posição dentro do grupo.
    pub order: u8,
    pub build: fn(&Vault, &App) -> Page,
}

type VaultRow = fn(PathBuf) -> Row;

/// Cada página e linha com o dono.
#[derive(Default)]
struct Registry {
    pages: Vec<(&'static str, SettingsPage)>,
    vault_rows: Vec<(&'static str, VaultRow)>,
}

impl Global for Registry {}

pub fn register_settings_page(cx: &mut Registrar, page: SettingsPage) {
    let owner = cx.owner();
    cx.default_global::<Registry>().pages.push((owner, page));
}

/// Uma linha na seção do vault aberto, na página "Arquivos".
pub fn register_vault_row(cx: &mut Registrar, row: VaultRow) {
    let owner = cx.owner();
    cx.default_global::<Registry>()
        .vault_rows
        .push((owner, row));
}

/// As páginas dos donos ligados.
pub(super) fn pages(cx: &App) -> impl Iterator<Item = SettingsPage> {
    cx.try_global::<Registry>()
        .into_iter()
        .flat_map(|registry| enabled(cx, &registry.pages))
}

/// As linhas dos donos ligados.
pub(super) fn vault_rows(cx: &App) -> impl Iterator<Item = VaultRow> {
    cx.try_global::<Registry>()
        .into_iter()
        .flat_map(|registry| enabled(cx, &registry.vault_rows))
}
