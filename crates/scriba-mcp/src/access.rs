//! Acesso por vault, escolha do vault e guarda de caminhos (M6, M7, M9).
//! Os erros já saem traduzidos pelo `Host::message`.

use std::path::{Path, PathBuf};

use scriba_core::vault::VaultPath;
use serde_json::Value;

use crate::Server;

/// Nível de acesso do agente a um vault (configuração global do app).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Off,
    Read,
    Write,
}

/// Limite de texto gravado por chamada.
pub const MAX_WRITE: usize = 1 << 20;

/// Chaves `mcp.*` usadas pelo crate, para conferir os locales.
pub const MESSAGE_KEYS: &[&str] = &[
    "mcp.error.access_off",
    "mcp.error.read_only",
    "mcp.error.vault_required",
    "mcp.error.vault_unknown",
    "mcp.error.vault_fixed",
    "mcp.error.path_invalid",
    "mcp.error.not_note",
    "mcp.error.too_large",
    "mcp.error.exists",
    "mcp.error.not_found",
    "mcp.error.stale",
    "mcp.error.match_none",
    "mcp.error.match_many",
    "mcp.error.invalid_value",
    "mcp.error.task_changed",
    "mcp.error.agents_off",
    "mcp.error.tasks_off",
    "mcp.error.daily_off",
    "mcp.error.note_required",
    "mcp.error.folder_not_empty",
];

pub fn vault_name(root: &Path) -> String {
    root.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string())
}

impl Server {
    fn fail(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.host.message(key, args)
    }

    /// Vault por nome de pasta (entre os conhecidos) ou por caminho.
    fn find_vault(&self, spec: &str) -> Option<PathBuf> {
        let known = self.host.known_vaults();
        let by_name = known.iter().find(|p| vault_name(p) == spec);
        let by_path = known.iter().find(|p| p.as_path() == Path::new(spec));
        by_name
            .or(by_path)
            .cloned()
            .or_else(|| Path::new(spec).is_dir().then(|| PathBuf::from(spec)))
    }

    /// Vault da chamada, com o acesso relido do host (desligar vale na hora).
    pub fn resolve(&self, args: &Value, write: bool) -> Result<PathBuf, String> {
        let asked = args.get("vault").and_then(Value::as_str);
        let unknown = |s: &str| self.fail("mcp.error.vault_unknown", &[("vault", s)]);
        let root = match (&self.fixed_vault, asked) {
            (Some(fixed), asked) => {
                let root = self.find_vault(fixed).ok_or_else(|| unknown(fixed))?;
                if asked.is_some_and(|a| self.find_vault(a).as_ref() != Some(&root)) {
                    let name = vault_name(&root);
                    return Err(self.fail("mcp.error.vault_fixed", &[("vault", &name)]));
                }
                root
            }
            (None, Some(asked)) => self.find_vault(asked).ok_or_else(|| unknown(asked))?,
            (None, None) => return Err(self.fail("mcp.error.vault_required", &[])),
        };
        let name = vault_name(&root);
        match self.host.access(&root) {
            Access::Off => Err(self.fail("mcp.error.access_off", &[("vault", &name)])),
            Access::Read if write => Err(self.fail("mcp.error.read_only", &[("vault", &name)])),
            _ => Ok(root),
        }
    }

    /// Caminho relativo seguro: sem `..`, absoluto, unidade nem segmento oculto.
    pub fn vault_path(&self, raw: &str) -> Result<VaultPath, String> {
        let invalid = || self.fail("mcp.error.path_invalid", &[("path", raw)]);
        let path = VaultPath::new(raw).map_err(|_| invalid())?;
        if path.as_str().split('/').any(|s| s.starts_with('.')) {
            return Err(invalid());
        }
        Ok(path)
    }

    /// Como `vault_path`, mas exige uma nota.
    pub fn note_path(&self, raw: &str) -> Result<VaultPath, String> {
        let path = self.vault_path(raw)?;
        if path.is_note() {
            Ok(path)
        } else {
            Err(self.fail("mcp.error.not_note", &[("path", raw)]))
        }
    }

    pub fn check_write_size(&self, text: &str) -> Result<(), String> {
        if text.len() > MAX_WRITE {
            return Err(self.fail("mcp.error.too_large", &[("limit", "1 MiB")]));
        }
        Ok(())
    }
}
