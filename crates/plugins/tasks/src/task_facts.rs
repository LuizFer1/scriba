//! As tarefas que a leitura do vault tira de cada nota.

use std::collections::HashSet;
use std::path::Path;

use gpui_kit::App;
use scriba_features::tasks::{Task, parse_note};

use scriba_shell::views::vault_scan::{self, NoteReader, VaultScan};

/// As tarefas de uma nota, por linha.
pub struct NoteTasks(Vec<Task>);

pub fn reader() -> NoteReader {
    NoteReader::new(|path, text| NoteTasks(parse_note(Path::new(path.as_str()), text)))
}

/// Todas as tarefas, por nota e por linha: dependências, ids e relatórios
/// enxergam também as pastas excluídas.
pub fn tasks(scan: &VaultScan) -> impl Iterator<Item = &Task> {
    scan.facts::<NoteTasks>().flat_map(|(_, note)| &note.0)
}

/// As tarefas que o usuário vê: fora das pastas excluídas.
pub fn shown_tasks(scan: &VaultScan) -> impl Iterator<Item = &Task> {
    scan.shown_facts::<NoteTasks>()
        .flat_map(|(_, note)| &note.0)
}

/// As tarefas que o usuário vê agora; `None` antes da primeira leitura.
pub fn ready_tasks(cx: &App) -> Option<Vec<Task>> {
    let scan = vault_scan::try_shared(cx)?;
    let scan = scan.read(cx);
    scan.is_ready()
        .then(|| shown_tasks(scan).cloned().collect())
}

pub fn ids(scan: &VaultScan) -> HashSet<String> {
    tasks(scan)
        .filter_map(|task| task.fields.id.clone())
        .collect()
}
