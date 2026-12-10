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

fn insert(table: &mut Table, key: String, path: &VaultPath) -> bool {
    let paths = table.entry(key).or_default();
    if paths.iter().any(|(_, p)| p == path) {
        return false;
    }
    paths.push((path.as_str().to_lowercase(), path.clone()));
    true
}

fn delete(table: &mut Table, key: &str, path: &VaultPath) -> bool {
    let Some(paths) = table.get_mut(key) else {
        return false;
    };
    let before = paths.len();
    paths.retain(|(_, p)| p != path);
    let removed = paths.len() != before;
    if paths.is_empty() {
        table.remove(key);
    }
    removed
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

/// O destino como a resolução o compara.
fn normalized(target: &str) -> String {
    target.trim().replace('\\', "/").to_lowercase()
}

/// As entradas das tabelas de nomes que decidem para onde um destino leva. Só
/// uma mudança nelas muda o resultado, para a mesma nota de origem.
pub(super) struct Keys {
    /// Último segmento: procurado nos arquivos, como está e com `.md`.
    pub name: String,
    /// Procurado nos apelidos; um destino relativo não passa por eles.
    pub alias: Option<String>,
}

impl Keys {
    /// O destino termina numa pasta: o arquivo procurado depende de onde se
    /// parte.
    pub fn unpredictable(&self) -> bool {
        matches!(self.name.as_str(), "" | "." | "..")
    }
}

/// `None` para um link para a própria nota, que não depende de nomes.
pub(super) fn keys(target: &str) -> Option<Keys> {
    let target = normalized(target);
    if target.is_empty() {
        return None;
    }
    Some(Keys {
        name: target.rsplit('/').next().unwrap_or(&target).to_owned(),
        alias: (!is_relative(&target)).then(|| target.trim_start_matches('/').to_owned()),
    })
}

impl Names {
    /// `true` se o arquivo ainda não estava lá.
    pub fn add_file(&mut self, path: &VaultPath) -> bool {
        insert(&mut self.files, path.name().to_lowercase(), path)
    }

    /// `true` se o arquivo estava lá.
    pub fn remove_file(&mut self, path: &VaultPath) -> bool {
        delete(&mut self.files, &path.name().to_lowercase(), path)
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
        let target = normalized(target);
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
