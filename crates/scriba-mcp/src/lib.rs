//! Servidor MCP do Scriba: JSON-RPC por stdio, sem interface gráfica.
//! O aplicativo implementa `Host`; as ferramentas ficam em `tools/`.

mod protocol;
mod tools;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use scriba_core::vault::VaultPath;

pub use protocol::serve;

/// Nível de acesso do agente a um vault (configuração global do app).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Off,
    Read,
    Write,
}

/// Ponte entre o servidor e o aplicativo.
pub trait Host {
    fn known_vaults(&self) -> Vec<PathBuf>;
    fn access(&self, vault: &Path) -> Access;
    /// Arquivo do cache do índice do vault, se existir.
    fn index_cache(&self, vault: &Path) -> Option<PathBuf>;
    /// Avisa o app de que o servidor alterou estas notas.
    fn changed(&self, vault: &Path, paths: &[PathBuf]);
    fn open(&self, vault: &Path, note: &VaultPath, line: Option<u32>) -> Result<(), String>;
    /// Mensagem traduzida pelo i18n do app (V4).
    fn message(&self, key: &str, args: &[(&str, &str)]) -> String;
}

pub struct Server {
    // Lidos pelas ferramentas das próximas tarefas.
    #[allow(dead_code)]
    host: Box<dyn Host>,
    #[allow(dead_code)]
    fixed_vault: Option<String>,
}

impl Server {
    pub fn new(host: Box<dyn Host>, fixed_vault: Option<String>) -> Self {
        Self { host, fixed_vault }
    }
}
