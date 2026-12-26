//! Servidor MCP do Scriba: JSON-RPC por stdio, sem interface gráfica.
//! O aplicativo implementa `Host`; as ferramentas ficam em `tools/`.

mod access;
mod protocol;
mod session;
mod tools;

#[cfg(test)]
mod organize_tests;
#[cfg(test)]
mod read_tests;
#[cfg(test)]
mod tasks_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod write_tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use scriba_core::index::IndexData;
use scriba_core::vault::VaultPath;

pub use access::{Access, MESSAGE_KEYS};
pub use protocol::serve;

/// Ponte entre o servidor e o aplicativo.
pub trait Host {
    fn known_vaults(&self) -> Vec<PathBuf>;
    fn access(&self, vault: &Path) -> Access;
    /// Se o plugin está ligado nas configurações do app.
    fn plugin_on(&self, _id: &str) -> bool {
        true
    }
    /// Arquivo do cache do índice do vault, se existir.
    fn index_cache(&self, vault: &Path) -> Option<PathBuf>;
    /// Avisa o app de que o servidor alterou estas notas.
    fn changed(&self, vault: &Path, paths: &[PathBuf]);
    /// Manda para a lixeira do sistema (D38); nunca apaga de vez.
    fn trash(&self, path: &Path) -> Result<(), String>;
    fn open(&self, vault: &Path, note: &VaultPath, line: Option<u32>) -> Result<(), String>;
    /// Mensagem traduzida pelo i18n do app (V4).
    fn message(&self, key: &str, args: &[(&str, &str)]) -> String;
}

pub struct Server {
    host: Box<dyn Host>,
    fixed_vault: Option<String>,
    indexes: HashMap<PathBuf, IndexData>,
}

impl Server {
    pub fn new(host: Box<dyn Host>, fixed_vault: Option<String>) -> Self {
        Self {
            host,
            fixed_vault,
            indexes: HashMap::new(),
        }
    }
}
