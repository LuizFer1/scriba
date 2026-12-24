//! Tarefas e eventos de todas as notas do vault, lidos fora da thread da
//! interface e atualizados só nas notas que mudaram.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

use gpui_kit::{AppContext as _, Context, Task as Job};
use scriba_core::vault::{ExcludedFolders, VaultPath};
use scriba_features::tasks::{Task, parse_note};
use scriba_features::time::events::Event;

use crate::workspace::fs::VaultFs;

/// O que basta para saber se um arquivo mudou.
type Meta = (Option<SystemTime>, u64);

#[derive(Clone)]
struct NoteData {
    meta: Meta,
    tasks: Vec<Task>,
    event: Option<Event>,
}

fn meta_of(path: &Path) -> Option<Meta> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok(), metadata.len()))
}

fn parse(path: &VaultPath, text: &str, meta: Meta) -> NoteData {
    NoteData {
        meta,
        tasks: parse_note(Path::new(path.as_str()), text),
        // Um evento ilegível fica de fora; a nota continua como está.
        event: Event::from_note(text).ok().flatten(),
    }
}

#[derive(Default)]
pub struct VaultScan {
    fs: Option<VaultFs>,
    notes: BTreeMap<VaultPath, NoteData>,
    excluded: ExcludedFolders,
    /// Notas a conferir assim que a leitura em andamento terminar.
    pending: Option<Vec<VaultPath>>,
    ready: bool,
    generation: u64,
    /// Muda quando alguma nota muda; chave de cache de consultas.
    revision: u64,
    job: Option<Job<()>>,
}

impl VaultScan {
    /// Troca de vault: esquece tudo.
    pub fn reset(&mut self, fs: Option<VaultFs>, cx: &mut Context<Self>) {
        let generation = self.generation + 1;
        let revision = self.revision + 1;
        *self = Self {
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

    /// Todas as tarefas, por nota e por linha: dependências, ids e relatórios
    /// enxergam também as pastas excluídas.
    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.notes.values().flat_map(|note| note.tasks.iter())
    }

    /// As tarefas que o usuário vê: fora das pastas excluídas.
    pub fn shown_tasks(&self) -> impl Iterator<Item = &Task> {
        self.notes
            .iter()
            .filter(|(path, _)| !self.excluded.contains(path))
            .flat_map(|(_, note)| note.tasks.iter())
    }

    pub fn events(&self) -> impl Iterator<Item = (&VaultPath, &Event)> {
        self.notes
            .iter()
            .filter_map(|(path, note)| Some((path, note.event.as_ref()?)))
    }

    pub fn ids(&self) -> HashSet<String> {
        self.tasks()
            .filter_map(|task| task.fields.id.clone())
            .collect()
    }

    /// Confere as notas `paths`, que são todas as do vault.
    pub fn sync(&mut self, paths: Vec<VaultPath>, cx: &mut Context<Self>) {
        let Some(fs) = self.fs.clone() else {
            return;
        };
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
        let work = cx.background_spawn(async move {
            let mut changed = Vec::new();
            let mut present = HashSet::new();
            for path in paths {
                let Some(meta) = fs.absolute(&path).ok().and_then(|file| meta_of(&file)) else {
                    continue;
                };
                present.insert(path.clone());
                if known.get(&path) == Some(&meta) {
                    continue;
                }
                match fs.read(&path) {
                    Ok(note) => {
                        let data = parse(&path, &note.content, meta);
                        changed.push((path, data));
                    }
                    // Não é UTF-8, ou sumiu: não há tarefas a mostrar.
                    Err(_) => {
                        present.remove(&path);
                    }
                }
            }
            (changed, present)
        });
        self.job = Some(cx.spawn(async move |this, cx| {
            let (changed, present) = work.await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.job = None;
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
        let Some(fs) = &self.fs else {
            return;
        };
        let meta = fs.absolute(path).ok().and_then(|file| meta_of(&file));
        let meta = meta.unwrap_or((None, 0));
        self.notes.insert(path.clone(), parse(path, text, meta));
        self.revision += 1;
        cx.notify();
    }
}
