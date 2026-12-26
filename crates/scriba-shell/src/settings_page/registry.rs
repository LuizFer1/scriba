//! Onde os recursos inscrevem as suas páginas e linhas de configurações.

use std::path::PathBuf;

use gpui_kit::{App, Global};

use super::Vault;
use super::model::{Page, Row, Section};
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
    /// Recebe, no fim, as de [`register_vault_section`].
    pub takes_vault_sections: bool,
}

type VaultRow = fn(PathBuf) -> Row;
type VaultSection = fn(&Vault) -> Section;

/// Cada página e linha com o dono.
#[derive(Default)]
struct Registry {
    pages: Vec<(&'static str, SettingsPage)>,
    vault_rows: Vec<(&'static str, VaultRow)>,
    vault_sections: Vec<(&'static str, VaultSection)>,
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

/// Uma seção de opções do vault que mais de um plugin usa. Cada um a registra, e
/// ela aparece uma vez enquanto um deles está ligado.
pub fn register_vault_section(cx: &mut Registrar, section: VaultSection) {
    let owner = cx.owner();
    cx.default_global::<Registry>()
        .vault_sections
        .push((owner, section));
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

/// As seções dos donos ligados.
pub(super) fn vault_sections(vault: &Vault, cx: &App) -> Vec<Section> {
    let registered = cx
        .try_global::<Registry>()
        .into_iter()
        .flat_map(|registry| enabled(cx, &registry.vault_sections));
    once_each(registered.map(|build| build(vault)))
}

/// Uma seção por título, a primeira de cada, na ordem de chegada.
fn once_each(sections: impl Iterator<Item = Section>) -> Vec<Section> {
    let mut kept: Vec<Section> = Vec::new();
    for section in sections {
        if kept.iter().all(|one| one.title_key != section.title_key) {
            kept.push(section);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_two_plugins_register_comes_once() {
        let cards = ["a", "a", "b"].map(|key| Section::card(key, Vec::new()));
        let titles: Vec<_> = once_each(cards.into_iter())
            .iter()
            .map(|section| section.title_key)
            .collect();
        assert_eq!(titles, [Some("a"), Some("b")]);
    }
}
