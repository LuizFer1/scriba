//! O grupo "Vault aberto" da página Arquivos: o acesso dos agentes (MCP) a ele.

use std::path::{Path, PathBuf};

use gpui_kit::component::setting::{SettingField, SettingGroup, SettingItem};
use gpui_kit::{App, Entity, SharedString};

use super::search::searchable;
use crate::app;
use crate::i18n::t;
use crate::settings::AgentAccess;
use crate::workspace::store::VaultStore;

const CHOICES: [(&str, &str, AgentAccess); 3] = [
    ("off", "settings.agent_access.off", AgentAccess::Off),
    ("read", "settings.agent_access.read", AgentAccess::Read),
    ("write", "settings.agent_access.write", AgentAccess::Write),
];

/// O vault aberto que grava `.scriba/`; o avulso e a janela vazia não têm a linha.
pub(super) fn open_vault(store: &Entity<VaultStore>, cx: &App) -> Option<PathBuf> {
    let store = store.read(cx);
    store
        .root()
        .filter(|_| store.is_persisted())
        .map(Path::to_owned)
}

fn value_of(access: AgentAccess) -> SharedString {
    CHOICES
        .iter()
        .find(|(_, _, choice)| *choice == access)
        .map_or("off", |(value, _, _)| value)
        .into()
}

/// Grava a escolha (`off`, `read` ou `write`) para o vault; outro valor é ignorado.
pub fn choose_access(vault: &Path, value: &str, cx: &mut App) {
    if let Some((_, _, access)) = CHOICES.iter().find(|(name, _, _)| *name == value) {
        app::update_settings(cx, |settings| settings.set_access(vault, *access));
    }
}

pub(super) fn agent_access_group(root: PathBuf) -> SettingGroup {
    let options = CHOICES
        .iter()
        .map(|(value, key, _)| (SharedString::from(*value), t(key)))
        .collect();
    let vault = root.clone();
    SettingGroup::new()
        .title(t("settings.vault_open"))
        .description(root.display().to_string())
        .item(searchable(
            SettingItem::new(
                t("settings.agent_access"),
                SettingField::dropdown(
                    options,
                    move |cx: &App| value_of(app::settings(cx).access_for(&root)),
                    move |value: SharedString, cx: &mut App| choose_access(&vault, &value, cx),
                ),
            )
            .description(t("settings.agent_access.help")),
            "settings.agent_access",
            Some("settings.agent_access.help"),
        ))
}

#[cfg(test)]
mod tests {
    use gpui_kit::AppContext as _;

    use super::*;

    #[gpui_kit::test]
    fn only_a_persisted_open_vault_has_the_row(cx: &mut gpui_kit::TestAppContext) {
        let root = tempfile::tempdir().unwrap();
        let store = cx.new(|_| VaultStore::default());
        assert_eq!(cx.update(|cx| open_vault(&store, cx)), None);
        for persist in [false, true] {
            store.update(cx, |store, cx| store.open(root.path(), persist, cx));
            let found = cx.update(|cx| open_vault(&store, cx));
            assert_eq!(found.is_some(), persist);
        }
    }
}
