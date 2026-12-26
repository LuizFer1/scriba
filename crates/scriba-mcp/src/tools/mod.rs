//! Registro e despacho das ferramentas. Cada grupo ganha seu arquivo.

mod app;
mod organize;
mod read;
mod tasks;
mod vaults;
mod write;

use serde_json::{Value, json};

use crate::Server;
use crate::protocol::RpcError;

/// Definições (`name`, `description`, `inputSchema`) das ferramentas.
pub fn list(server: &Server) -> Vec<Value> {
    let mut tools = vec![vaults::definition()];
    tools.extend(read::definitions());
    tools.extend(write::definitions());
    tools.extend(organize::definitions());
    let tasks_on = server.host.plugin_on("tasks");
    tools.extend(
        tasks::definitions()
            .into_iter()
            .filter(|tool| tasks_on || !tasks::needs_tasks(tool["name"].as_str())),
    );
    tools.push(app::definition());
    tools
}

/// Resultado de falha de ferramenta: não é erro JSON-RPC (`isError`).
pub fn error_result(text: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": true })
}

/// Resultado de sucesso com texto.
pub fn ok_result(text: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": false })
}

pub fn call(server: &mut Server, name: &str, args: &Value) -> Result<Value, RpcError> {
    if let Some(result) = read::call(server, name, args) {
        return Ok(result);
    }
    if let Some(result) = write::call(server, name, args) {
        return Ok(result);
    }
    if let Some(result) = organize::call(server, name, args) {
        return Ok(result);
    }
    if let Some(result) = tasks::call(server, name, args) {
        return Ok(result);
    }
    match name {
        "open_in_app" => Ok(app::call(server, args)),
        "list_vaults" => Ok(vaults::call(server, args)),
        _ => Err(RpcError::params(format!("Unknown tool: {name}"))),
    }
}
