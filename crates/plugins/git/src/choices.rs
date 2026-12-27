//! As escolhas do Git neste computador.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use gpui_kit::App;
use scriba_core::vault::vault_key;
use scriba_shell::views::host;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A chave das configurações do computador.
const SETTING: &str = "git";

/// O que se escolhe para o Git neste computador, pelo caminho de cada vault:
/// nunca em `.scriba/`, que viaja com ele.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    /// Os autorizados a chamar o `git`.
    pub(crate) vaults: Vec<String>,
    /// Os que sincronizam sozinhos, e a cada quantos minutos.
    auto: BTreeMap<String, u32>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

impl Choices {
    pub(crate) fn read(cx: &App) -> Self {
        host::setting(cx, SETTING)
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default()
    }

    pub(crate) fn authorized(&self, vault: &Path) -> bool {
        vault_key(vault).is_some_and(|key| self.vaults.contains(&key))
    }

    pub(crate) fn interval(&self, vault: &Path) -> Option<Duration> {
        let minutes = *self.auto.get(&vault_key(vault)?)?;
        // Menos de 5 min só vem de um arquivo editado à mão.
        Some(Duration::from_secs(u64::from(minutes.max(5)) * 60))
    }

    pub(crate) fn write(&self, cx: &mut App) {
        if let Ok(value) = serde_json::to_value(self) {
            host::set_setting(cx, SETTING, value);
        }
    }
}
