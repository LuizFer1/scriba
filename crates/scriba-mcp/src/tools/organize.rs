//! Organizar o vault: `rename_note`, `move_note` e `delete_note` (acesso write).
//! Mover leva os links das outras notas; apagar vai para a lixeira do sistema.

use std::fs;

use serde_json::{Value, json};

use scriba_core::index::move_with_links;
use scriba_core::vault::{Vault, VaultPath};

use crate::Server;

use super::read::{text_arg, tool};
use super::write::failure;
use super::{error_result, ok_result};

type Tool = fn(&mut Server, &Value) -> Result<Value, String>;

pub fn definitions() -> Vec<Value> {
    let path =
        json!({ "type": "string", "description": "Note or folder path relative to the vault." });
    vec![
        tool(
            "rename_note",
            "Rename a note or folder in place, rewriting links in other notes. Refused if the name is taken.",
            json!({ "path": path, "new_name": { "type": "string", "description": "New file or folder name, without folders." } }),
            &["path", "new_name"],
        ),
        tool(
            "move_note",
            "Move a note or folder to a new path, rewriting links in other notes. Refused if the destination exists.",
            json!({ "path": path, "to": { "type": "string", "description": "New path relative to the vault." } }),
            &["path", "to"],
        ),
        tool(
            "delete_note",
            "Move a note, or an empty folder, to the system trash.",
            json!({ "path": path }),
            &["path"],
        ),
    ]
}

/// `None` quando `name` não é uma ferramenta de organização.
pub fn call(server: &mut Server, name: &str, args: &Value) -> Option<Value> {
    let run: Tool = match name {
        "rename_note" => rename_note,
        "move_note" => move_note,
        "delete_note" => delete_note,
        _ => return None,
    };
    Some(match run(server, args) {
        Ok(value) => ok_result(&value.to_string()),
        Err(text) => error_result(&text),
    })
}

fn rename_note(server: &mut Server, args: &Value) -> Result<Value, String> {
    // O acesso vem antes de qualquer outra validação (M6).
    server.resolve(args, true)?;
    let from = server.vault_path(text_arg(args, "path"))?;
    let name = text_arg(args, "new_name");
    let to = server
        .vault_path(name)
        .ok()
        .filter(|_| !name.contains('/'))
        .and_then(|_| VaultPath::child(from.parent().as_ref(), name).ok())
        .ok_or_else(|| {
            server
                .host
                .message("mcp.error.path_invalid", &[("path", name)])
        })?;
    relocate(server, args, from, to)
}

fn move_note(server: &mut Server, args: &Value) -> Result<Value, String> {
    server.resolve(args, true)?;
    let from = server.vault_path(text_arg(args, "path"))?;
    let to = server.vault_path(text_arg(args, "to"))?;
    relocate(server, args, from, to)
}

/// Move com os links, avisa o host (origem, destino e notas reescritas) e resume.
fn relocate(
    server: &mut Server,
    args: &Value,
    from: VaultPath,
    to: VaultPath,
) -> Result<Value, String> {
    let root = server.resolve(args, true)?;
    let vault = Vault::open(&root).map_err(|e| failure(server, &e, &from))?;
    let absolute = vault
        .absolute_path(&from)
        .map_err(|e| failure(server, &e, &from))?;
    let is_folder = fs::symlink_metadata(&absolute).is_ok_and(|m| m.is_dir());
    // Só notas mudam de lugar como arquivo; pasta não pode ganhar nome de nota.
    let allowed = if is_folder {
        !to.is_note()
    } else {
        from.is_note() && to.is_note()
    };
    if !allowed {
        return Err(server
            .host
            .message("mcp.error.not_note", &[("path", from.as_str())]));
    }
    server.index(&root);
    let data = server.indexes.entry(root.clone()).or_default();
    let report = move_with_links(&vault, data, &from, &to).map_err(|e| failure(server, &e, &to))?;
    let touched = [&from, &report.moved]
        .into_iter()
        .chain(&report.rewritten)
        .filter_map(|p| vault.absolute_path(p).ok())
        .collect::<Vec<_>>();
    server.host.changed(&root, &touched);
    let failed: Vec<&str> = report.failed.iter().map(VaultPath::as_str).collect();
    Ok(json!({
        "moved": report.moved.as_str(),
        "links": report.links,
        "notes": report.notes,
        "failed": failed,
    }))
}

fn delete_note(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, true)?;
    let raw = text_arg(args, "path");
    let path = server.vault_path(raw)?;
    let vault = Vault::open(&root).map_err(|e| failure(server, &e, &path))?;
    let absolute = vault
        .absolute_path(&path)
        .map_err(|e| failure(server, &e, &path))?;
    let metadata = fs::symlink_metadata(&absolute)
        .map_err(|_| server.host.message("mcp.error.not_found", &[("path", raw)]))?;
    if metadata.is_dir() {
        let empty = fs::read_dir(&absolute).is_ok_and(|mut entries| entries.next().is_none());
        if !empty {
            return Err(server
                .host
                .message("mcp.error.folder_not_empty", &[("path", raw)]));
        }
    } else if !path.is_note() {
        return Err(server.host.message("mcp.error.not_note", &[("path", raw)]));
    }
    server.host.trash(&absolute)?;
    server.index(&root);
    server.host.changed(&root, &[absolute]);
    Ok(json!({ "deleted": path.as_str() }))
}
