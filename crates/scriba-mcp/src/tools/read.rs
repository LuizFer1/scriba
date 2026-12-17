//! Ferramentas de leitura: `list_notes`, `read_note`, `search`, `backlinks`,
//! `outgoing_links` e `list_tags`. Caminhos sempre relativos ao vault.

use serde_json::{Map, Value, json};

use scriba_core::frontmatter::{self, Value as Field};
use scriba_core::vault::{ExcludedFolders, Vault, VaultConfig, VaultPath};

use crate::Server;

use super::{error_result, ok_result};

const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 200;

type Tool = fn(&mut Server, &Value) -> Result<Value, String>;

pub(super) fn tool(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
    let mut properties = json!({ "vault": { "type": "string", "description": "Vault name or path (optional when the server is bound to one vault)." } });
    if let (Some(all), Some(extra)) = (properties.as_object_mut(), props.as_object()) {
        all.extend(extra.clone());
    }
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
    })
}

pub fn definitions() -> Vec<Value> {
    let path =
        json!({ "path": { "type": "string", "description": "Note path relative to the vault." } });
    vec![
        tool(
            "list_notes",
            "List notes (paths relative to the vault), optionally only inside a folder.",
            json!({ "folder": { "type": "string", "description": "Folder relative to the vault." } }),
            &[],
        ),
        tool(
            "read_note",
            "Read a note: text, frontmatter properties and a stamp for later edits.",
            path.clone(),
            &["path"],
        ),
        tool(
            "search",
            "Search notes by text. Supports \"phrase\", tag:#x, path:folder and -exclusions.",
            json!({
                "query": { "type": "string" },
                "limit": { "type": "integer", "description": "Default 20, maximum 200." },
            }),
            &["query"],
        ),
        tool(
            "backlinks",
            "Links from other notes that point to a note.",
            path.clone(),
            &["path"],
        ),
        tool(
            "outgoing_links",
            "Links written in a note, with where each one resolves.",
            path,
            &["path"],
        ),
        tool(
            "list_tags",
            "All tags in the vault with their note counts.",
            json!({}),
            &[],
        ),
    ]
}

/// `None` quando `name` não é uma ferramenta de leitura.
pub fn call(server: &mut Server, name: &str, args: &Value) -> Option<Value> {
    let run: Tool = match name {
        "list_notes" => list_notes,
        "read_note" => read_note,
        "search" => search,
        "backlinks" => backlinks,
        "outgoing_links" => outgoing_links,
        "list_tags" => list_tags,
        _ => return None,
    };
    Some(match run(server, args) {
        Ok(value) => ok_result(&value.to_string()),
        Err(text) => error_result(&text),
    })
}

pub(super) fn text_arg<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("")
}

pub(super) fn excluded(root: &std::path::Path) -> ExcludedFolders {
    ExcludedFolders::new(&VaultConfig::read(root).excluded_folders)
}

fn list_notes(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, false)?;
    let folder = match text_arg(args, "folder") {
        "" => None,
        raw => Some(server.vault_path(raw)?),
    };
    let prefix = folder.map(|f| format!("{f}/"));
    let hidden = excluded(&root);
    let notes: Vec<&str> = server
        .index(&root)
        .files()
        .filter(|file| file.is_note() && !hidden.contains(file))
        .filter(|file| prefix.as_ref().is_none_or(|p| file.as_str().starts_with(p)))
        .map(VaultPath::as_str)
        .collect();
    Ok(json!({ "notes": notes }))
}

fn field_json(field: &frontmatter::Property) -> Value {
    match &field.value {
        Some(Field::Scalar(text)) => json!(text),
        Some(Field::List(items)) => json!(items),
        Some(Field::Unsupported) => json!(field.raw),
        None => Value::Null,
    }
}

fn read_note(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, false)?;
    let raw = text_arg(args, "path");
    let path = server.note_path(raw)?;
    let invalid = || {
        server
            .host
            .message("mcp.error.path_invalid", &[("path", raw)])
    };
    let note = Vault::open(&root)
        .and_then(|vault| vault.read(&path))
        .map_err(|_| invalid())?;
    let mut properties = Map::new();
    for field in frontmatter::properties(&note.content).unwrap_or_default() {
        properties.insert(field.key.clone(), field_json(&field));
    }
    Ok(json!({
        "path": path.as_str(),
        "text": note.content,
        "properties": properties,
        "stamp": note.stamp.to_token(),
    }))
}

fn search(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, false)?;
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_LIMIT, |n| usize::try_from(n).unwrap_or(MAX_LIMIT))
        .clamp(1, MAX_LIMIT);
    let hidden = excluded(&root);
    let hits = server
        .index(&root)
        .search
        .search(text_arg(args, "query"), limit, |path| {
            !hidden.contains(path)
        });
    let results: Vec<Value> = hits
        .iter()
        .map(|hit| json!({ "path": hit.path.as_str(), "line": hit.line, "snippet": hit.snippet }))
        .collect();
    Ok(json!({ "results": results }))
}

fn backlinks(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, false)?;
    let path = server.note_path(text_arg(args, "path"))?;
    let links: Vec<Value> = server
        .index(&root)
        .links
        .backlinks(&path)
        .iter()
        .map(|r| json!({ "source": r.source.as_str(), "line": r.link.line, "context": r.link.context }))
        .collect();
    Ok(json!({ "backlinks": links }))
}

fn outgoing_links(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, false)?;
    let path = server.note_path(text_arg(args, "path"))?;
    let links: Vec<Value> = server
        .index(&root)
        .links
        .outgoing(&path)
        .iter()
        .map(|o| {
            json!({
                "target": o.link.target,
                "fragment": o.link.fragment,
                "resolved": o.resolved.as_ref().map(VaultPath::as_str),
                "embed": o.link.embed,
                "line": o.link.line,
            })
        })
        .collect();
    Ok(json!({ "links": links }))
}

fn list_tags(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, false)?;
    let tags: Vec<Value> = server
        .index(&root)
        .links
        .tags()
        .iter()
        .map(|t| json!({ "name": t.name, "count": t.count }))
        .collect();
    Ok(json!({ "tags": tags }))
}
