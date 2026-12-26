//! Achar uma nota pelo nome, como um wikilink escrito na raiz do vault.

use crate::links::{LinkKind, Names};

use super::{Vault, VaultError, VaultPath};

impl Vault {
    /// Resolve `name` como `[[name]]`: com ou sem `.md`, sem diferenciar
    /// maiúsculas, a cópia mais próxima da raiz vence. Apelidos não entram.
    /// Só notas `.md` e os arquivos das extensões `others` contam: nunca um
    /// `config.json` ou `.js`.
    pub fn find_note(&self, name: &str, others: &[&str]) -> Result<Option<VaultPath>, VaultError> {
        if name.trim().is_empty() {
            return Ok(None);
        }
        let mut names = Names::default();
        let found = |f: &VaultPath| f.is_note() || others.iter().any(|e| f.has_extension(e));
        for file in self.files()?.into_iter().filter(found) {
            names.add_file(&file);
        }
        let root = VaultPath::new("root.md")?;
        Ok(names.resolve(&root, name, LinkKind::Wiki))
    }
}
