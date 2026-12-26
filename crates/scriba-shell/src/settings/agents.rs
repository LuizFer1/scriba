//! Acesso de agentes (MCP) por vault, na configuração global (M6): nunca em `.scriba/`.

use std::path::Path;

use scriba_core::vault::vault_key;
use serde::{Deserialize, Serialize};

use super::Settings;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentAccess {
    #[default]
    Off,
    Read,
    Write,
}

impl Settings {
    /// O acesso do vault; sem chave (vault inexistente ou sem entrada), `Off`.
    pub fn access_for(&self, vault: &Path) -> AgentAccess {
        vault_key(vault)
            .and_then(|key| self.agent_access.get(&key).copied())
            .unwrap_or_default()
    }

    pub fn set_access(&mut self, vault: &Path, access: AgentAccess) {
        if let Some(key) = vault_key(vault) {
            self.agent_access.insert(key, access);
        }
    }
}
