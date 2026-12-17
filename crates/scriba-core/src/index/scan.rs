//! A varredura do disco contra o que se conhece.

use std::collections::BTreeMap;
use std::path::Path;

use super::{Delta, FileMeta, Scope, join};
use crate::cache::parallel_map;
use crate::vault::{Vault, VaultPath};

/// Arquivos visíveis dentro de `folder` (`None` é a raiz), como a árvore os vê:
/// sem ocultos nem links simbólicos.
fn walk(dir: &Path, folder: Option<&VaultPath>, out: &mut Vec<(VaultPath, FileMeta)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let (Ok(kind), Ok(path)) = (entry.file_type(), VaultPath::child(folder, &name)) else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            walk(&entry.path(), Some(&path), out);
        } else if let Ok(metadata) = entry.metadata() {
            out.push((path, FileMeta::of(&metadata)));
        }
    }
}

/// Compara o disco com `known`, que traz tudo o que se conhece dentro de
/// `scope`. Roda em qualquer thread.
pub fn scan(root: &Path, scope: &Scope, known: BTreeMap<VaultPath, FileMeta>) -> Delta {
    let mut found = Vec::new();
    match scope {
        Scope::All => walk(root, None, &mut found),
        Scope::Paths(paths) => {
            for path in paths {
                let full = join(root, path);
                // No Windows o nome antigo de uma troca de maiúsculas ainda
                // abre o arquivo.
                let spelled = std::fs::canonicalize(&full).is_ok_and(|real| {
                    real.file_name().and_then(|n| n.to_str()) == Some(path.name())
                });
                if !spelled {
                    continue;
                }
                match std::fs::symlink_metadata(&full) {
                    Ok(meta) if meta.is_dir() => walk(&full, Some(path), &mut found),
                    Ok(meta) if meta.is_file() => found.push((path.clone(), FileMeta::of(&meta))),
                    _ => {}
                }
            }
        }
    }
    let mut known = known;
    let vault = Vault::open(root).ok();
    let mut unchanged = Vec::new();
    found.retain(|(path, meta)| {
        let same = known.remove(path) == Some(*meta);
        if same {
            unchanged.push((path.clone(), *meta));
        }
        !same
    });
    let contents = parallel_map(&found, |(path, _)| {
        path.is_note()
            .then(|| vault.as_ref()?.read(path).ok())
            .flatten()
            .map(|note| note.content)
    });
    Delta {
        changed: found
            .into_iter()
            .zip(contents)
            .map(|((path, meta), content)| (path, content, meta))
            .collect(),
        unchanged,
        removed: known.into_keys().collect(),
    }
}
