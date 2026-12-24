//! Dados dos índices do vault (D43): o que se sabe de cada arquivo, as
//! mudanças a aplicar e a varredura que as acha. Sem dependência de interface.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::cache::{Cache, Row, Writer, extract_all};
use crate::links::{LinkIndex, LinkKind, blocks};
use crate::search::SearchIndex;
use crate::vault::{Vault, VaultPath};

mod refactor;
mod scan;
#[cfg(test)]
mod tests;

pub use refactor::{MoveReport, move_with_links};
pub use scan::scan;

/// O que basta para saber se um arquivo mudou. A criação só informa
/// `file.ctime`: o cache não a guarda e ela não conta na comparação.
#[derive(Clone, Copy, Debug)]
pub struct FileMeta {
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    len: u64,
}

impl PartialEq for FileMeta {
    fn eq(&self, other: &Self) -> bool {
        self.modified == other.modified && self.len == other.len
    }
}

impl FileMeta {
    pub fn of(metadata: &std::fs::Metadata) -> Self {
        Self {
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            len: metadata.len(),
        }
    }

    /// Quando o arquivo mudou por último, se o disco disse.
    pub fn modified(&self) -> Option<SystemTime> {
        self.modified
    }

    /// Quando o arquivo foi criado, se o disco disse.
    pub fn created(&self) -> Option<SystemTime> {
        self.created
    }

    /// Tamanho em bytes.
    pub fn size(&self) -> u64 {
        self.len
    }

    /// Do disco; sem ele, só o tamanho `fallback_len` é conhecido.
    pub fn read(root: &Path, path: &VaultPath, fallback_len: u64) -> Self {
        match std::fs::metadata(join(root, path)) {
            Ok(metadata) => Self::of(&metadata),
            Err(_) => Self {
                modified: None,
                created: None,
                len: fallback_len,
            },
        }
    }
}

/// Apelidos e ids de bloco de uma nota.
type Targets = (Vec<String>, Vec<String>);

/// Os índices em si.
#[derive(Default)]
pub struct IndexData {
    pub links: LinkIndex,
    pub search: SearchIndex,
    /// Notas e anexos conhecidos.
    files: BTreeMap<VaultPath, FileMeta>,
    /// Texto das notas incorporadas (`![[…]]`), pedido a cada quadro.
    embeds: RefCell<BTreeMap<VaultPath, Arc<str>>>,
    /// Muda quando um link ou embed pode passar a levar a outra coisa.
    epoch: u64,
    /// Muda a cada alteração do que está indexado; chave de cache de consultas.
    revision: u64,
}

impl IndexData {
    /// Notas e anexos do vault, em ordem.
    pub fn files(&self) -> impl Iterator<Item = &VaultPath> {
        self.files.keys()
    }

    /// Os arquivos que estão em `path` (ele mesmo ou dentro dele).
    pub fn files_under(&self, path: &VaultPath) -> Vec<VaultPath> {
        let inside = format!("{path}/");
        self.files
            .keys()
            .filter(|file| *file == path || file.as_str().starts_with(&inside))
            .cloned()
            .collect()
    }

    /// Texto de uma nota para incorporar, lido uma vez e guardado.
    pub fn embedded(&self, vault: &Vault, path: &VaultPath) -> Option<Arc<str>> {
        if let Some(text) = self.embeds.borrow().get(path) {
            return Some(text.clone());
        }
        let text = Arc::<str>::from(vault.read(path).ok()?.content);
        self.embeds.borrow_mut().insert(path.clone(), text.clone());
        Some(text)
    }

    /// Resolve um alvo escrito na nota `from`, como wikilink ou link Markdown.
    pub fn resolve_any(&self, from: &VaultPath, target: &str) -> Option<VaultPath> {
        self.links
            .resolve(from, target, LinkKind::Markdown)
            .or_else(|| self.links.resolve(from, target, LinkKind::Wiki))
    }

    /// Índices vazios que seguem a contagem de `revision`.
    pub fn with_revision(revision: u64) -> Self {
        Self {
            revision,
            ..Self::default()
        }
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn files_len(&self) -> usize {
        self.files.len()
    }

    pub fn meta(&self, path: &VaultPath) -> Option<FileMeta> {
        self.files.get(path).copied()
    }

    /// O que se conhece dentro de `scope`.
    pub fn known_in(&self, scope: &Scope) -> BTreeMap<VaultPath, FileMeta> {
        match scope {
            Scope::All => self.files.clone(),
            Scope::Paths(paths) => paths
                .iter()
                .flat_map(|path| self.files_under(path))
                .filter_map(|file| self.meta(&file).map(|meta| (file, meta)))
                .collect(),
        }
    }

    /// Soma as contagens de `older` (mais `epoch_bump`), para que chaves de
    /// cache antigas não voltem a valer.
    pub fn take_counters_from(&mut self, older: &IndexData, epoch_bump: u64) {
        self.epoch += older.epoch + epoch_bump;
        self.revision += older.revision + 1;
    }

    /// Passa `old` (arquivo ou pasta) para `new`; devolve os pares movidos.
    pub fn rename_paths(
        &mut self,
        old: &VaultPath,
        new: &VaultPath,
    ) -> Vec<(VaultPath, VaultPath)> {
        self.epoch += 1;
        self.revision += 1;
        let moves = moves_for(&self.files_under(old), old, new);
        for (from, to) in &moves {
            if let Some(meta) = self.files.remove(from) {
                self.files.insert(to.clone(), meta);
            }
            self.search.rename(from, to);
            self.embeds.borrow_mut().remove(from);
        }
        self.links
            .rename_all(moves.iter().map(|(from, to)| (from, to)));
        moves
    }

    pub fn put(&mut self, path: &VaultPath, content: Option<&str>, meta: FileMeta) {
        let delta = Delta {
            changed: vec![(path.clone(), content.map(str::to_owned), meta)],
            removed: Vec::new(),
            unchanged: Vec::new(),
        };
        self.apply(delta, &HashSet::new());
    }

    /// Aplica o que mudou, menos o que está em `skip`. Extrai as notas em
    /// paralelo e resolve os links uma vez só.
    pub fn apply(&mut self, delta: Delta, skip: &HashSet<VaultPath>) -> bool {
        let mut removed = delta.removed;
        removed.retain(|path| !skip.contains(path));
        let mut notes = Vec::new();
        // Anexos, e notas que não são UTF-8: só o nome interessa.
        let mut others = Vec::new();
        let mut changed = !removed.is_empty();
        for (path, content, meta) in delta.changed {
            if skip.contains(&path) {
                continue;
            }
            changed = true;
            let embedded = self.embeds.borrow_mut().remove(&path).is_some();
            // Um anexo que muda também: a imagem guardada pelo editor ficou
            // velha.
            if embedded || !self.files.contains_key(&path) || !path.is_note() {
                self.epoch += 1;
            }
            self.files.insert(path.clone(), meta);
            match content {
                Some(content) if path.is_note() => notes.push((path, content)),
                _ => others.push(path),
            }
        }
        for (path, fresh) in delta.unchanged {
            if let Some(meta) = self.files.get_mut(&path) {
                meta.created = fresh.created;
            }
        }
        for path in &removed {
            self.epoch += 1;
            self.search.remove(path);
            self.files.remove(path);
            self.embeds.borrow_mut().remove(path);
        }
        for path in &others {
            self.search.remove(path);
        }
        let targets_before: Vec<_> = notes
            .iter()
            .map(|(path, _)| self.targets_of(path))
            .collect();
        let extracted = extract_all(&notes).into_iter().zip(&notes);
        let search = &mut self.search;
        let links: Vec<_> = extracted
            .map(|((data, prepared), (path, _))| {
                search.insert(path, prepared);
                (path.clone(), data)
            })
            .collect();
        self.links.update_all(&removed, links, &others);
        // Um `[[apelido]]` ou `[[nota#^id]]` guardado pelo editor ficou com a
        // resposta velha.
        let retargeted = |((path, _), old): (&(VaultPath, _), Option<Targets>)| {
            old.is_some() && old != self.targets_of(path)
        };
        if notes.iter().zip(targets_before).any(retargeted) {
            self.epoch += 1;
        }
        self.revision += u64::from(changed);
        changed
    }

    /// O que outras notas podem citar em `path`: apelidos e ids de bloco.
    fn targets_of(&self, path: &VaultPath) -> Option<Targets> {
        let aliases = self.links.note(path)?.aliases.clone();
        let content = self.search.content(path)?;
        let ids = blocks(content).into_iter().filter_map(|b| b.id).collect();
        Some((aliases, ids))
    }
}

/// Os pares antigo → novo ao mover `old` (arquivo ou pasta) para `new`.
pub fn moves_for(
    files: &[VaultPath],
    old: &VaultPath,
    new: &VaultPath,
) -> Vec<(VaultPath, VaultPath)> {
    files
        .iter()
        .filter_map(|file| {
            let rest = file.as_str().get(old.as_str().len()..)?;
            let to = VaultPath::new(&format!("{new}{rest}")).ok()?;
            Some((file.clone(), to))
        })
        .collect()
}

/// A primeira leitura do vault: o que o cache em `file` lembra, conferido contra
/// o disco. O resultado é o mesmo com ou sem cache.
pub fn first_read(root: &Path, file: Option<PathBuf>, flat: bool) -> (IndexData, Option<Writer>) {
    read_with(root, file.and_then(Cache::open), flat)
}

/// Como `first_read`, mas sem nunca gravar no cache (o servidor MCP).
pub fn first_read_readonly(root: &Path, cache: Option<Cache>, flat: bool) -> IndexData {
    read_with(root, cache, flat).0
}

fn read_with(root: &Path, mut cache: Option<Cache>, flat: bool) -> (IndexData, Option<Writer>) {
    let remembered = cache.as_mut().map(Cache::load).unwrap_or_default();
    let known = remembered
        .iter()
        .map(|row| {
            let meta = FileMeta {
                modified: row.modified,
                created: None,
                len: row.len,
            };
            (row.path.clone(), meta)
        })
        .collect();
    let read_at = SystemTime::now();
    let mut delta = scan(root, &Scope::All, known, flat);
    let writer = cache.filter(|c| !c.is_read_only()).map(Cache::into_writer);
    if let Some(writer) = &writer {
        delta.store_in(writer, read_at);
    }
    // Do cache o que não mudou; do disco o resto, já em `delta`.
    let stale: HashSet<VaultPath> = delta
        .changed
        .iter()
        .map(|(path, ..)| path)
        .chain(&delta.removed)
        .cloned()
        .collect();
    delta.removed.clear();
    let unchanged = remembered.into_iter().filter(|r| !stale.contains(&r.path));
    delta.changed.extend(unchanged.map(|row| {
        let meta = FileMeta {
            modified: row.modified,
            created: None,
            len: row.len,
        };
        (row.path, row.content, meta)
    }));
    let mut data = IndexData::default();
    data.apply(delta, &HashSet::new());
    (data, writer)
}

/// O que mudou no disco em relação ao conhecido.
#[derive(Default)]
pub struct Delta {
    changed: Vec<(VaultPath, Option<String>, FileMeta)>,
    /// Metadados lidos do disco de quem não mudou: só a criação é aproveitada.
    unchanged: Vec<(VaultPath, FileMeta)>,
    removed: Vec<VaultPath>,
}

impl Delta {
    /// Grava no cache o que mudou e o que sumiu.
    pub fn store_in(&self, writer: &Writer, read_at: SystemTime) {
        let rows = self.changed.iter().map(|(path, content, meta)| Row {
            path: path.clone(),
            modified: meta.modified,
            len: meta.len,
            content: content.clone(),
        });
        writer.store(rows.collect(), self.removed.clone(), read_at);
    }
}

/// Onde procurar mudanças.
#[derive(Clone, Debug)]
pub enum Scope {
    All,
    /// Arquivos ou pastas, relativos ao vault.
    Paths(HashSet<VaultPath>),
}

impl Scope {
    pub fn merge(&mut self, other: Scope) {
        match (self, other) {
            (Scope::All, _) => {}
            (this, Scope::All) => *this = Scope::All,
            (Scope::Paths(mine), Scope::Paths(more)) => mine.extend(more),
        }
    }
}

pub fn join(root: &Path, path: &VaultPath) -> PathBuf {
    let mut full = root.to_owned();
    full.extend(path.as_str().split('/'));
    full
}
