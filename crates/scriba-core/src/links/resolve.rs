//! Resolução de destinos como o Obsidian faz: nome sem diferenciar maiúsculas,
//! caminho por sufixo e apelidos.

use std::collections::HashMap;

use crate::vault::VaultPath;

use super::LinkKind;

/// Caminhos agrupados por uma chave em minúsculas, cada um com o seu caminho
/// também em minúsculas.
type Table = HashMap<String, Vec<(String, VaultPath)>>;

#[derive(Clone, Debug, Default)]
pub(super) struct Names {
    /// Todos os arquivos, pelo nome com extensão.
    files: Table,
    aliases: Table,
}

fn insert(table: &mut Table, key: String, path: &VaultPath) {
    let paths = table.entry(key).or_default();
    if !paths.iter().any(|(_, p)| p == path) {
        paths.push((path.as_str().to_lowercase(), path.clone()));
    }
}

fn delete(table: &mut Table, key: &str, path: &VaultPath) {
    if let Some(paths) = table.get_mut(key) {
        paths.retain(|(_, p)| p != path);
        if paths.is_empty() {
            table.remove(key);
        }
    }
}

/// A melhor entre as candidatas: caminho exato, depois o menos profundo, a
/// mesma pasta da origem e, por fim, a ordem alfabética.
fn best<'a>(
    candidates: impl Iterator<Item = &'a (String, VaultPath)>,
    wanted: &str,
    from: &VaultPath,
) -> Option<VaultPath> {
    let folder = from.parent();
    candidates
        .min_by_key(|(lower, path)| {
            (
                lower != wanted,
                lower.matches('/').count(),
                path.parent() != folder,
                lower,
                path,
            )
        })
        .map(|(_, path)| path.clone())
}

/// Aplica um destino relativo (`./`, `../`) a partir da pasta da origem.
/// `None` se sair da raiz.
fn join(from: &VaultPath, target: &str) -> Option<String> {
    let folder = from.parent();
    let mut parts: Vec<&str> = folder
        .as_ref()
        .map_or_else(Vec::new, |f| f.as_str().split('/').collect());
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

pub(super) fn is_relative(target: &str) -> bool {
    target.starts_with("./") || target.starts_with("../")
}

impl Names {
    pub fn add_file(&mut self, path: &VaultPath) {
        insert(&mut self.files, path.name().to_lowercase(), path);
    }

    pub fn remove_file(&mut self, path: &VaultPath) {
        delete(&mut self.files, &path.name().to_lowercase(), path);
    }

    pub fn add_aliases(&mut self, path: &VaultPath, aliases: &[String]) {
        for alias in aliases {
            insert(&mut self.aliases, alias.to_lowercase(), path);
        }
    }

    pub fn remove_aliases(&mut self, path: &VaultPath, aliases: &[String]) {
        for alias in aliases {
            delete(&mut self.aliases, &alias.to_lowercase(), path);
        }
    }

    /// Arquivos cujo caminho é `wanted` ou termina em `/wanted`.
    fn matching(&self, wanted: &str, from: &VaultPath, exact: bool) -> Option<VaultPath> {
        let name = wanted.rsplit('/').next().unwrap_or(wanted);
        let candidates = self.files.get(name)?.iter().filter(|(lower, _)| {
            lower == wanted
                || (!exact
                    && lower
                        .strip_suffix(wanted)
                        .is_some_and(|rest| rest.ends_with('/')))
        });
        best(candidates, wanted, from)
    }

    /// `target` vale como nota (`target.md`) ou como nome completo de arquivo.
    fn file(&self, target: &str, from: &VaultPath, exact: bool) -> Option<VaultPath> {
        self.matching(&format!("{target}.md"), from, exact)
            .or_else(|| self.matching(target, from, exact))
    }

    pub fn resolve(&self, from: &VaultPath, target: &str, kind: LinkKind) -> Option<VaultPath> {
        let target = target.trim().replace('\\', "/").to_lowercase();
        if target.is_empty() {
            return Some(from.clone());
        }
        if is_relative(&target) {
            let joined = join(from, &target)?.to_lowercase();
            return self.file(&joined, from, true);
        }
        let target = target.trim_start_matches('/');
        if kind == LinkKind::Markdown
            && let Some(joined) = join(from, target)
            && let Some(found) = self.file(&joined.to_lowercase(), from, true)
        {
            return Some(found);
        }
        self.file(target, from, false)
            .or_else(|| best(self.aliases.get(target)?.iter(), target, from))
    }
}
