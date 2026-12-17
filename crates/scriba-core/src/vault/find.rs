//! Achar uma nota pelo nome, como um wikilink escrito na raiz do vault.

use crate::links::{LinkKind, Names};

use super::{Vault, VaultError, VaultPath};

impl Vault {
    /// Resolve `name` como `[[name]]`: com ou sem `.md`, sem diferenciar
    /// maiúsculas, a cópia mais próxima da raiz vence. Apelidos não entram.
    /// Só notas `.md` e bases `.base` contam: nunca um `config.json` ou `.js`.
    pub fn find_note(&self, name: &str) -> Result<Option<VaultPath>, VaultError> {
        if name.trim().is_empty() {
            return Ok(None);
        }
        let mut names = Names::default();
        for file in self
            .files()?
            .into_iter()
            .filter(|f| f.is_note() || f.is_base())
        {
            names.add_file(&file);
        }
        let root = VaultPath::new("root.md")?;
        Ok(names.resolve(&root, name, LinkKind::Wiki))
    }
}
