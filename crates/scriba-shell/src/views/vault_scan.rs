//! Todas as notas do vault, lidas uma vez fora da thread da interface e
//! relidas só quando mudam. Quem quer algo delas inscreve um [`NoteReader`],
//! que roda só com o dono ligado.

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Task as Job};
use scriba_core::vault::{ExcludedFolders, VaultPath};

use crate::plugins::{BASE, Registrar};
use crate::workspace::fs::VaultFs;

/// O que basta para saber se um arquivo mudou.
type Meta = (Option<SystemTime>, u64);

/// O que um leitor tirou de uma nota.
type Fact = Box<dyn Any + Send>;

type Read = dyn Fn(&VaultPath, &str) -> Fact + Send + Sync;

/// Um leitor registrado: recebe cada nota lida e guarda o que quiser dela.
#[derive(Clone)]
pub struct NoteReader {
    kind: TypeId,
    read: Arc<Read>,
}

impl NoteReader {
    /// `T` identifica o leitor: dois leitores não podem devolver o mesmo tipo.
    pub fn new<T: Send + 'static>(read: fn(&VaultPath, &str) -> T) -> Self {
        Self {
            kind: TypeId::of::<T>(),
            read: Arc::new(move |path, text| Box::new(read(path, text))),
        }
    }
}

struct NoteData {
    meta: Meta,
    facts: HashMap<TypeId, Fact>,
}

fn meta_of(path: &Path) -> Option<Meta> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok(), metadata.len()))
}

fn parse(readers: &[NoteReader], path: &VaultPath, text: &str, meta: Meta) -> NoteData {
    let facts = readers
        .iter()
        .map(|reader| (reader.kind, (reader.read)(path, text)))
        .collect();
    NoteData { meta, facts }
}

#[derive(Default)]
pub struct VaultScan {
    /// Todos os inscritos, com o dono.
    readers: Vec<(&'static str, NoteReader)>,
    /// Os de dono ligado, um por tipo: os que rodam.
    active: Vec<NoteReader>,
    fs: Option<VaultFs>,
    notes: BTreeMap<VaultPath, NoteData>,
    excluded: ExcludedFolders,
    /// Notas a conferir assim que a leitura em andamento terminar.
    pending: Option<Vec<VaultPath>>,
    ready: bool,
    generation: u64,
    /// Muda quando alguma nota muda; chave de cache de consultas.
    revision: u64,
    files_read: u64,
    job: Option<Job<()>>,
}

impl VaultScan {
    /// Uma leitura com `readers` sempre ligados.
    pub fn new(readers: Vec<NoteReader>) -> Self {
        let mut scan = Self {
            readers: readers.into_iter().map(|reader| (BASE, reader)).collect(),
            ..Self::default()
        };
        scan.active = scan.wanted(|_| true);
        scan
    }

    /// Os donos dos leitores inscritos; um dono pode aparecer mais de uma vez.
    pub(super) fn owners(&self) -> impl Iterator<Item = &'static str> {
        self.readers.iter().map(|(owner, _)| *owner)
    }

    fn wanted(&self, on: impl Fn(&str) -> bool) -> Vec<NoteReader> {
        let mut wanted: Vec<NoteReader> = Vec::new();
        for (owner, reader) in &self.readers {
            if on(owner) && wanted.iter().all(|other| other.kind != reader.kind) {
                wanted.push(reader.clone());
            }
        }
        wanted
    }

    /// Recalcula quem roda. Se o conjunto mudou, esquece o que leu e devolve
    /// `true`: quem chama relê com a lista das notas.
    pub fn set_active(&mut self, on: impl Fn(&str) -> bool, cx: &mut Context<Self>) -> bool {
        let wanted = self.wanted(on);
        let same = wanted.len() == self.active.len()
            && wanted
                .iter()
                .all(|reader| self.active.iter().any(|other| other.kind == reader.kind));
        if same {
            return false;
        }
        self.active = wanted;
        self.reset(self.fs.clone(), cx);
        true
    }

    /// Troca de vault: esquece tudo.
    pub fn reset(&mut self, fs: Option<VaultFs>, cx: &mut Context<Self>) {
        let generation = self.generation + 1;
        let revision = self.revision + 1;
        *self = Self {
            readers: std::mem::take(&mut self.readers),
            active: std::mem::take(&mut self.active),
            fs,
            generation,
            revision,
            excluded: std::mem::take(&mut self.excluded),
            ..Self::default()
        };
        cx.notify();
    }

    /// Muda quando alguma nota muda.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Passou a primeira leitura. Sem vault, nunca.
    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Pastas cujas tarefas ficam fora do painel; eventos e ids seguem valendo.
    pub fn set_excluded(&mut self, excluded: ExcludedFolders, cx: &mut Context<Self>) {
        if self.excluded != excluded {
            self.excluded = excluded;
            cx.notify();
        }
    }

    /// O que o leitor de `T` tirou de cada nota, por caminho.
    pub fn facts<T: 'static>(&self) -> impl Iterator<Item = (&VaultPath, &T)> {
        let kind = TypeId::of::<T>();
        self.notes
            .iter()
            .filter_map(move |(path, note)| Some((path, note.facts.get(&kind)?.downcast_ref()?)))
    }

    /// O mesmo, sem as notas das pastas excluídas.
    pub fn shown_facts<T: 'static>(&self) -> impl Iterator<Item = (&VaultPath, &T)> {
        self.facts()
            .filter(|(path, _)| !self.excluded.contains(path))
    }

    /// Quantos arquivos já foram abertos. Para os testes.
    pub fn files_read(&self) -> u64 {
        self.files_read
    }

    /// Confere as notas `paths`, que são todas as do vault.
    pub fn sync(&mut self, paths: Vec<VaultPath>, cx: &mut Context<Self>) {
        let Some(fs) = self.fs.clone() else {
            return;
        };
        // Sem quem leia, nenhum arquivo é aberto.
        if self.active.is_empty() {
            if !self.ready {
                self.ready = true;
                self.revision += 1;
                cx.notify();
            }
            return;
        }
        if self.job.is_some() {
            self.pending = Some(paths);
            return;
        }
        let known: HashMap<VaultPath, Meta> = self
            .notes
            .iter()
            .map(|(path, note)| (path.clone(), note.meta))
            .collect();
        let generation = self.generation;
        let readers = self.active.clone();
        let work = cx.background_spawn(async move {
            let mut changed = Vec::new();
            let mut opened = 0;
            let mut present = HashSet::new();
            for path in paths {
                let Some(meta) = fs.absolute(&path).ok().and_then(|file| meta_of(&file)) else {
                    continue;
                };
                present.insert(path.clone());
                if known.get(&path) == Some(&meta) {
                    continue;
                }
                opened += 1;
                match fs.read(&path) {
                    Ok(note) => {
                        let data = parse(&readers, &path, &note.content, meta);
                        changed.push((path, data));
                    }
                    // Não é UTF-8, ou sumiu: não há o que mostrar.
                    Err(_) => {
                        present.remove(&path);
                    }
                }
            }
            (changed, present, opened)
        });
        self.job = Some(cx.spawn(async move |this, cx| {
            let (changed, present, opened) = work.await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.job = None;
                this.files_read += opened;
                let before = this.notes.len();
                this.notes.retain(|path, _| present.contains(path));
                let dirty = !this.ready || before != this.notes.len() || !changed.is_empty();
                this.notes.extend(changed);
                this.revision += u64::from(dirty);
                this.ready = true;
                if dirty {
                    cx.notify();
                }
                if let Some(paths) = this.pending.take() {
                    this.sync(paths, cx);
                }
            })
            .ok();
        }));
    }

    /// Uma mudança feita pelo próprio aplicativo vale na hora, mesmo que a aba
    /// ainda não tenha sido gravada.
    pub fn put(&mut self, path: &VaultPath, text: &str, cx: &mut Context<Self>) {
        let Some(fs) = self.fs.as_ref().filter(|_| !self.active.is_empty()) else {
            return;
        };
        let meta = fs.absolute(path).ok().and_then(|file| meta_of(&file));
        let meta = meta.unwrap_or((None, 0));
        let data = parse(&self.active, path, text, meta);
        self.notes.insert(path.clone(), data);
        self.revision += 1;
        cx.notify();
    }
}

/// A leitura do aplicativo.
struct Shared(Entity<VaultScan>);

impl Global for Shared {}

/// Cria a leitura, se ainda não há uma: a base a observa mesmo sem leitor.
pub(super) fn init(cx: &mut App) {
    if !cx.has_global::<Shared>() {
        let scan = cx.new(|_| VaultScan::default());
        cx.set_global(Shared(scan));
    }
}

/// Inscreve um leitor; só vale antes de o primeiro vault abrir.
pub fn register_reader(cx: &mut Registrar, reader: NoteReader) {
    let owner = cx.owner();
    let cx: &mut App = cx;
    init(cx);
    shared(cx).update(cx, |scan, _| scan.readers.push((owner, reader)));
}

/// A leitura do aplicativo, a mesma para todas as vistas.
pub fn shared(cx: &App) -> Entity<VaultScan> {
    cx.global::<Shared>().0.clone()
}

/// O mesmo, ou `None` sem o aplicativo iniciado.
pub fn try_shared(cx: &App) -> Option<Entity<VaultScan>> {
    cx.try_global::<Shared>().map(|shared| shared.0.clone())
}

#[cfg(test)]
#[path = "vault_scan_tests.rs"]
mod tests;
