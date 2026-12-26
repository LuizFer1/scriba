//! A nota de um evento novo: o nome do arquivo e onde ela é criada.

use gpui_kit::Context;
use scriba_core::vault::VaultPath;
use scriba_features::time::events::Event;

use scriba_shell::views::vault_scan;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::fs::FsError;

/// Um nome de arquivo válido nos dois sistemas.
pub fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '#' | '^' | '[' | ']' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    name.trim().trim_matches('.').trim().to_owned()
}

/// Cria a nota de um evento na pasta de eventos do vault, sem sobrescrever
/// nada: um nome já usado ganha um número.
pub fn create_event_note(
    workspace: &mut Workspace,
    name: &str,
    event: &Event,
    cx: &mut Context<Workspace>,
) -> Result<VaultPath, FsError> {
    let folder = workspace
        .store()
        .read(cx)
        .config()
        .events_folder()
        .trim_matches('/')
        .to_owned();
    let folder = if folder.is_empty() {
        None
    } else {
        Some(VaultPath::new(&folder).map_err(|_| FsError::NameInvalid)?)
    };
    let fs = workspace
        .vault()
        .read(cx)
        .fs
        .clone()
        .ok_or(FsError::NotFound)?;
    let name = fs.free_name(folder.as_ref(), name, ".md");
    let path = match &folder {
        Some(folder) => format!("{folder}/{name}"),
        None => name,
    };
    let path = if path.ends_with(".md") {
        path
    } else {
        format!("{path}.md")
    };
    let path = VaultPath::new(&path).map_err(|_| FsError::NameInvalid)?;
    let content = event.apply_to("");
    fs.create_note_at(&path, &content)?;
    workspace
        .index()
        .update(cx, |index, cx| index.note_saved(&path, &content, cx));
    let scan = vault_scan::shared(cx);
    scan.update(cx, |scan, cx| scan.put(&path, &content, cx));
    Ok(path)
}
