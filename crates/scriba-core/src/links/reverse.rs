//! O índice ao contrário: quem aponta para cada arquivo e quais notas precisam
//! ser resolvidas de novo quando um nome aparece ou some.

use std::borrow::Borrow;
use std::collections::{BTreeSet, HashMap};
use std::hash::Hash;

use crate::vault::VaultPath;

use super::Link;
use super::resolve::keys;

pub(super) type Sources = BTreeSet<VaultPath>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Reverse {
    /// Arquivo → notas com algum link que leva a ele.
    inbound: HashMap<VaultPath, Sources>,
    /// Último segmento do destino escrito → notas que o escrevem.
    by_name: HashMap<String, Sources>,
    /// Destino inteiro, que pode ser um apelido → notas que o escrevem.
    by_alias: HashMap<String, Sources>,
    /// Notas com destino que não termina em nome de arquivo (`a/`, `..`):
    /// qualquer mudança de nomes pode afetá-las.
    volatile: Sources,
}

fn add<K: Hash + Eq>(map: &mut HashMap<K, Sources>, key: K, source: &VaultPath) {
    let sources = map.entry(key).or_default();
    if !sources.contains(source) {
        sources.insert(source.clone());
    }
}

fn drop_from<K, Q>(map: &mut HashMap<K, Sources>, key: &Q, source: &VaultPath)
where
    K: Hash + Eq + Borrow<Q>,
    Q: Hash + Eq + ?Sized,
{
    if let Some(sources) = map.get_mut(key) {
        sources.remove(source);
        if sources.is_empty() {
            map.remove(key);
        }
    }
}

impl Reverse {
    pub fn insert(&mut self, source: &VaultPath, links: &[Link], targets: &[Option<VaultPath>]) {
        for link in links {
            let Some(keys) = keys(&link.target) else {
                continue;
            };
            if keys.unpredictable() {
                self.volatile.insert(source.clone());
            }
            add(&mut self.by_name, keys.name, source);
            if let Some(alias) = keys.alias {
                add(&mut self.by_alias, alias, source);
            }
        }
        for target in targets.iter().flatten() {
            add(&mut self.inbound, target.clone(), source);
        }
    }

    /// Desfaz [`Reverse::insert`], com os mesmos links e destinos.
    pub fn remove(&mut self, source: &VaultPath, links: &[Link], targets: &[Option<VaultPath>]) {
        for link in links {
            let Some(keys) = keys(&link.target) else {
                continue;
            };
            drop_from(&mut self.by_name, &keys.name, source);
            if let Some(alias) = keys.alias {
                drop_from(&mut self.by_alias, &alias, source);
            }
        }
        for target in targets.iter().flatten() {
            drop_from(&mut self.inbound, target, source);
        }
        self.volatile.remove(source);
    }

    pub fn sources(&self, target: &VaultPath) -> impl Iterator<Item = &VaultPath> {
        self.inbound.get(target).into_iter().flatten()
    }

    /// Junta a `out` as notas cujos links podem mudar de destino quando um
    /// arquivo chamado `name` (em minúsculas) aparece ou some.
    pub fn file_changed(&self, name: &str, out: &mut Sources) {
        // `[[x]]` procura `x.md` e `x`.
        let forms = [Some(name), name.strip_suffix(".md")];
        for form in forms.into_iter().flatten() {
            out.extend(self.by_name.get(form).into_iter().flatten().cloned());
        }
        out.extend(self.volatile.iter().cloned());
    }

    /// O mesmo para um apelido (em minúsculas).
    pub fn alias_changed(&self, alias: &str, out: &mut Sources) {
        out.extend(self.by_alias.get(alias).into_iter().flatten().cloned());
    }
}
