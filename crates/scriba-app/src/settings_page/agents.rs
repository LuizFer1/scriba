//! A linha "Acesso de agentes" do cartão "Vault aberto": o que o servidor MCP
//! pode fazer no vault.

use std::path::{Path, PathBuf};

use gpui_kit::{App, Entity};

use super::model::Row;
use crate::app;
use crate::i18n::t;
use crate::settings::AgentAccess;
use crate::theme::metrics::TEXT_SMALL;
use crate::workspace::chrome::segmented_sized;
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

/// Grava a escolha (`off`, `read` ou `write`) para o vault; outro valor é ignorado.
pub fn choose_access(vault: &Path, value: &str, cx: &mut App) {
    if let Some((_, _, access)) = CHOICES.iter().find(|(name, _, _)| *name == value) {
        app::update_settings(cx, |settings| settings.set_access(vault, *access));
    }
}

/// Desligado, leitura ou leitura e escrita, num segmentado.
pub(super) fn access_row(root: PathBuf) -> Row {
    Row::option(
        "settings.agent_access",
        Some("settings.agent_access.help"),
        move |_, cx| {
            let access = app::settings(cx).access_for(&root);
            let items = CHOICES
                .iter()
                .map(|(value, key, _)| (format!("settings-agent-{value}"), t(key)))
                .collect();
            let chosen = CHOICES.iter().position(|(_, _, choice)| *choice == access);
            let vault = root.clone();
            let pick = move |index: usize, _: &mut gpui_kit::Window, cx: &mut App| {
                choose_access(&vault, CHOICES[index].0, cx)
            };
            segmented_sized(
                "settings-agent-access",
                items,
                chosen,
                pick,
                (24., TEXT_SMALL),
                cx,
            )
        },
    )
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
