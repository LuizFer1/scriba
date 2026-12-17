//! `open_in_app`: pede ao aplicativo que mostre uma nota (e uma linha).

use serde_json::{Value, json};

use scriba_core::vault::VaultPath;

use crate::Server;

use super::read::{text_arg, tool};
use super::{error_result, ok_result};

pub fn definition() -> Value {
    tool(
        "open_in_app",
        "Open a note in the Scriba app, optionally at a line.",
        json!({
            "path": { "type": "string", "description": "Note path relative to the vault." },
            "line": { "type": "integer", "description": "Line to reveal (1-based)." },
        }),
        &["path"],
    )
}

pub fn call(server: &mut Server, args: &Value) -> Value {
    match open(server, args) {
        Ok(()) => ok_result(&json!({ "opened": text_arg(args, "path") }).to_string()),
        Err(text) => error_result(&text),
    }
}

fn open(server: &Server, args: &Value) -> Result<(), String> {
    let root = server.resolve(args, false)?;
    let path: VaultPath = server.note_path(text_arg(args, "path"))?;
    let line = args
        .get("line")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    server.host.open(&root, &path, line)
}
