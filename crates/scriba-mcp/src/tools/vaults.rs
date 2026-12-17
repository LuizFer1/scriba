//! `list_vaults`: vaults com acesso ligado (ou só o fixado).

use serde_json::{Value, json};

use crate::access::vault_name;
use crate::{Access, Server};

use super::{error_result, ok_result};

pub fn definition() -> Value {
    json!({
        "name": "list_vaults",
        "description": "List the vaults agents may use, with name, path and access (read or write).",
        "inputSchema": { "type": "object", "properties": {} },
    })
}

pub fn call(server: &Server, args: &Value) -> Value {
    let roots = match &server.fixed_vault {
        Some(_) => server.resolve(args, false).map(|root| vec![root]),
        None => Ok(server.host.known_vaults()),
    };
    let roots = match roots {
        Ok(roots) => roots,
        Err(text) => return error_result(&text),
    };
    let vaults: Vec<Value> = roots
        .iter()
        .filter_map(|root| {
            let access = match server.host.access(root) {
                Access::Off => return None,
                Access::Read => "read",
                Access::Write => "write",
            };
            Some(json!({ "name": vault_name(root), "path": root.display().to_string(), "access": access }))
        })
        .collect();
    ok_result(&json!({ "vaults": vaults }).to_string())
}
