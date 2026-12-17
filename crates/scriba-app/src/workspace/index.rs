//! Índices de links e de busca do vault (D43), montados fora da thread da
//! interface e atualizados aos poucos.
//!
//! O conteúdo indexado é o mesmo que o editor mostra (o arquivo sem o BOM), de
//! modo que as posições dos índices valem para o texto aberto.
//!
//! Gravações do próprio aplicativo entram na hora; o resto vem de comparar o
//! disco com o que se conhece (tamanho e data), só nos caminhos avisados pelo
//! vigia ou, quando ele se perde, no vault inteiro.
//!
//! Na abertura, o que se conhece vem do cache ([`scriba_core::cache`]), e só o
//! que mudou é lido. O cache recebe só o que foi lido do disco: uma nota salva
//! pelo aplicativo é relida na abertura seguinte.

use std::cell::{Ref, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use gpui_kit::{Context, Task};
use scriba_core::cache::{Cache, Row, Writer, extract_all, parallel_map};
use scriba_core::links::{LinkIndex, LinkKind, blocks};
use scriba_core::search::SearchIndex;
use scriba_core::vault::{Vault, VaultPath};

use crate::app;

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
pub fn first_read(root: &Path, file: Option<PathBuf>) -> (IndexData, Option<Writer>) {
    let mut cache = file.and_then(Cache::open);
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
    let mut delta = scan(root, &Scope::All, known);
    let writer = cache.map(Cache::into_writer);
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

/// Os índices do vault aberto. As vistas observam: muda quando algo é
/// indexado.
#[derive(Default)]
pub struct VaultIndex {
    data: Rc<RefCell<IndexData>>,
    root: Option<PathBuf>,
    /// Muda a cada vault aberto: respostas atrasadas são descartadas.
    generation: u64,
    ready: bool,
    running: Option<Task<()>>,
    /// Pedido que chegou com uma varredura em andamento.
    pending: Option<Scope>,
    /// Atualizado pelo aplicativo durante a varredura: o que ela leu é velho.
    touched: HashSet<VaultPath>,
    /// Grava no cache o que as varreduras lerem.
    cache: Option<Writer>,
}

impl VaultIndex {
    /// Os índices, para ler. Não guarde o empréstimo.
    pub fn data(&self) -> Ref<'_, IndexData> {
        self.data.borrow()
    }

    /// Os índices compartilhados, para quem não tem `cx` (resolvedores).
    pub fn shared(&self) -> Rc<RefCell<IndexData>> {
        self.data.clone()
    }

    /// `false` enquanto o vault ainda está sendo lido.
    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Muda quando os links e embeds precisam ser resolvidos de novo.
    pub fn epoch(&self) -> u64 {
        self.data.borrow().epoch()
    }

    /// Muda a cada alteração do conteúdo indexado.
    pub fn revision(&self) -> u64 {
        self.data.borrow().revision()
    }

    /// Para quem vai reescrever arquivos e não pode esperar: se o vault ainda
    /// está sendo lido, lê tudo agora.
    pub fn ensure_current(&mut self, cx: &mut Context<Self>) {
        if self.ready {
            return;
        }
        let Some(root) = &self.root else { return };
        // Sem cache: a leitura em andamento ainda o está usando.
        let (mut data, _) = first_read(root, None);
        data.take_counters_from(&self.data.borrow(), 0);
        *self.data.borrow_mut() = data;
        // A varredura em andamento ficou velha.
        self.generation += 1;
        self.running = None;
        self.pending = None;
        self.ready = true;
        cx.notify();
    }

    /// Começa a indexar o vault em `root`.
    pub fn open(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.close(cx);
        self.root = Some(root);
        self.sync(Scope::All, cx);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        // A contagem segue subindo: um cache por revisão não pode confundir vaults.
        let revision = self.data.borrow().revision() + 1;
        self.data = Rc::new(RefCell::new(IndexData::with_revision(revision)));
        self.root = None;
        self.ready = false;
        self.running = None;
        self.pending = None;
        self.touched.clear();
        self.cache = None;
        cx.notify();
    }

    /// Uma gravação do próprio aplicativo: vale na hora.
    pub fn note_saved(&mut self, path: &VaultPath, content: &str, cx: &mut Context<Self>) {
        let Some(root) = &self.root else { return };
        let meta = FileMeta::read(root, path, content.len() as u64);
        self.data.borrow_mut().put(path, Some(content), meta);
        self.touched.insert(path.clone());
        cx.notify();
    }

    /// Um arquivo ou pasta passou de `old` para `new`.
    pub fn renamed(&mut self, old: &VaultPath, new: &VaultPath, cx: &mut Context<Self>) {
        // Os índices que estão sendo montados ainda têm o nome antigo.
        if !self.ready {
            self.pending = Some(Scope::All);
        }
        let moves = self.data.borrow_mut().rename_paths(old, new);
        for (from, to) in moves {
            self.touched.insert(from);
            self.touched.insert(to);
        }
        cx.notify();
    }

    /// Confere o disco em `scope`, em segundo plano.
    pub fn sync(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.running.is_some() {
            match &mut self.pending {
                Some(pending) => pending.merge(scope),
                None => self.pending = Some(scope),
            }
            return;
        }
        self.touched.clear();
        let generation = self.generation;
        // A primeira leitura monta os índices inteiros fora da interface.
        let first = !self.ready;
        let cache = app::index_cache_dir(cx).map(|dir| Cache::file_for(&dir, &root));
        let known = self.data.borrow().known_in(&scope);
        let work = cx.background_executor().spawn(async move {
            if first {
                let started = Instant::now();
                let (data, writer) = first_read(&root, cache);
                // Para medir a abertura do aplicativo de verdade.
                if std::env::var_os("SCRIBA_TIMINGS").is_some() {
                    let files = data.files_len();
                    let elapsed = started.elapsed().as_millis();
                    eprintln!("scriba: índice pronto: {files} arquivos em {elapsed} ms");
                }
                (Some((data, writer)), Delta::default(), SystemTime::now())
            } else {
                let read_at = SystemTime::now();
                (None, scan(&root, &scope, known), read_at)
            }
        });
        self.running = Some(cx.spawn(async move |this, cx| {
            let (built, delta, read_at) = work.await;
            this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                if let Some(writer) = &this.cache {
                    delta.store_in(writer, read_at);
                }
                this.finish(built, delta, cx);
            })
            .ok();
        }));
        cx.notify();
    }

    fn finish(
        &mut self,
        built: Option<(IndexData, Option<Writer>)>,
        delta: Delta,
        cx: &mut Context<Self>,
    ) {
        self.running = None;
        let changed = match built {
            Some((mut built, writer)) => {
                self.cache = writer;
                // O que o aplicativo gravou enquanto isso é mais novo.
                let newer = self.data.borrow();
                for path in &self.touched {
                    if let Some(meta) = newer.meta(path)
                        && let Some(root) = &self.root
                        && let Ok(content) = std::fs::read_to_string(join(root, path))
                    {
                        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
                        built.put(path, Some(content), meta);
                    }
                }
                built.take_counters_from(&newer, 1);
                drop(newer);
                // No lugar: os resolvedores já seguram esta referência.
                *self.data.borrow_mut() = built;
                self.ready = true;
                true
            }
            None => self.data.borrow_mut().apply(delta, &self.touched),
        };
        if let Some(scope) = self.pending.take() {
            self.sync(scope, cx);
        }
        if changed {
            cx.notify();
        }
    }
}

#[path = "index_bases.rs"]
mod bases;

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
