//! Ferramentas de escrita: `create_note`, `append_to_note`, `replace_in_note`
//! e `set_property`. Exigem acesso write e devolvem o carimbo novo.

use serde_json::{Value, json};

use scriba_core::frontmatter::{self, Value as Field};
use scriba_core::vault::{FileStamp, Vault, VaultError, VaultPath};

use crate::Server;

use super::read::{text_arg, tool};
use super::{error_result, ok_result};

type Tool = fn(&mut Server, &Value) -> Result<Value, String>;

pub fn definitions() -> Vec<Value> {
    let path =
        json!({ "path": { "type": "string", "description": "Note path relative to the vault." } });
    let stamp = json!({ "stamp": { "type": "string", "description": "Stamp from read_note; refused if the note changed since." } });
    let with = |extra: Value| {
        let mut props = path.clone();
        if let (Some(all), Some(more)) = (props.as_object_mut(), extra.as_object()) {
            all.extend(more.clone());
        }
        props
    };
    let stamped = |extra: Value| {
        with(extra)
            .as_object()
            .cloned()
            .map_or(Value::Null, |mut m| {
                m.extend(stamp.as_object().cloned().unwrap_or_default());
                Value::Object(m)
            })
    };
    vec![
        tool(
            "create_note",
            "Create a note; refused if the path already exists.",
            with(json!({ "text": { "type": "string" } })),
            &["path", "text"],
        ),
        tool(
            "append_to_note",
            "Append text to the end of a note, adding a line break first if needed.",
            with(json!({ "text": { "type": "string" } })),
            &["path", "text"],
        ),
        tool(
            "replace_in_note",
            "Replace a passage that appears exactly once in a note.",
            stamped(json!({ "old": { "type": "string" }, "new": { "type": "string" } })),
            &["path", "old", "new", "stamp"],
        ),
        tool(
            "set_property",
            "Set a frontmatter property (creates the block when missing).",
            stamped(json!({ "key": { "type": "string" }, "value": { "type": "string" } })),
            &["path", "key", "value", "stamp"],
        ),
    ]
}

/// `None` quando `name` não é uma ferramenta de escrita.
pub fn call(server: &mut Server, name: &str, args: &Value) -> Option<Value> {
    let run: Tool = match name {
        "create_note" => create_note,
        "append_to_note" => append_to_note,
        "replace_in_note" => replace_in_note,
        "set_property" => set_property,
        _ => return None,
    };
    Some(match run(server, args) {
        Ok(value) => ok_result(&value.to_string()),
        Err(text) => error_result(&text),
    })
}

/// Vault, caminho de nota e tamanho conferidos antes de qualquer gravação.
fn target(
    server: &Server,
    args: &Value,
    size_of: &str,
) -> Result<(std::path::PathBuf, VaultPath), String> {
    let root = server.resolve(args, true)?;
    let path = server.note_path(text_arg(args, "path"))?;
    server.check_write_size(text_arg(args, size_of))?;
    Ok((root, path))
}

pub(super) fn failure(server: &Server, error: &VaultError, path: &VaultPath) -> String {
    let key = match error {
        VaultError::AlreadyExists(_) => "mcp.error.exists",
        VaultError::NotFound(_) => "mcp.error.not_found",
        VaultError::Conflict(_) => "mcp.error.stale",
        _ => "mcp.error.path_invalid",
    };
    server.host.message(key, &[("path", path.as_str())])
}

/// Atualiza o índice da sessão, avisa o host e monta a resposta.
pub(super) fn finish(
    server: &mut Server,
    root: &std::path::Path,
    path: &VaultPath,
    stamp: FileStamp,
) -> Result<Value, String> {
    let absolute = Vault::open(root)
        .and_then(|vault| vault.absolute_path(path))
        .map_err(|e| failure(server, &e, path))?;
    server.index(root);
    server.host.changed(root, &[absolute]);
    Ok(json!({ "path": path.as_str(), "stamp": stamp.to_token() }))
}

fn create_note(server: &mut Server, args: &Value) -> Result<Value, String> {
    let (root, path) = target(server, args, "text")?;
    let (path, stamp) = Vault::open(&root)
        .and_then(|vault| vault.create_note(&path, text_arg(args, "text")))
        .map_err(|e| failure(server, &e, &path))?;
    finish(server, &root, &path, stamp)
}

/// Lê a nota, deixa `edit` produzir o texto novo e grava com o carimbo
/// pedido (ou o lido, quando a ferramenta não recebe carimbo).
pub(super) fn modify(
    server: &mut Server,
    args: &Value,
    needs_stamp: bool,
    edit: impl FnOnce(&Server, &str) -> Result<String, String>,
) -> Result<Value, String> {
    let root = server.resolve(args, true)?;
    let path = server.note_path(text_arg(args, "path"))?;
    let fail = |s: &Server, e: VaultError| failure(s, &e, &path);
    let vault = Vault::open(&root).map_err(|e| fail(server, e))?;
    let note = vault.read(&path).map_err(|e| fail(server, e))?;
    let stale = || {
        server
            .host
            .message("mcp.error.stale", &[("path", path.as_str())])
    };
    let expected = if needs_stamp {
        FileStamp::from_token(text_arg(args, "stamp")).ok_or_else(stale)?
    } else {
        note.stamp
    };
    if vault
        .has_changed(&path, &expected)
        .map_err(|e| fail(server, e))?
    {
        return Err(stale());
    }
    let text = edit(server, &note.content)?;
    server.check_write_size(&text)?;
    let stamp = vault
        .write(&path, &text, &expected)
        .map_err(|e| fail(server, e))?;
    finish(server, &root, &path, stamp)
}

fn append_to_note(server: &mut Server, args: &Value) -> Result<Value, String> {
    target(server, args, "text")?;
    modify(server, args, false, |_, content| {
        let gap = if content.is_empty() || content.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        Ok(format!("{content}{gap}{}", text_arg(args, "text")))
    })
}

fn replace_in_note(server: &mut Server, args: &Value) -> Result<Value, String> {
    let old = text_arg(args, "old");
    modify(server, args, true, |server, content| {
        let path = text_arg(args, "path");
        match content.matches(old).count() {
            1 if !old.is_empty() => Ok(content.replacen(old, text_arg(args, "new"), 1)),
            2.. => Err(server
                .host
                .message("mcp.error.match_many", &[("path", path)])),
            _ => Err(server
                .host
                .message("mcp.error.match_none", &[("path", path)])),
        }
    })
}

fn set_property(server: &mut Server, args: &Value) -> Result<Value, String> {
    modify(server, args, true, |_, content| {
        let value = Field::Scalar(text_arg(args, "value").to_owned());
        Ok(frontmatter::set(
            content,
            text_arg(args, "key"),
            Some(&value),
        ))
    })
}
