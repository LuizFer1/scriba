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
    let on = |tool: &Value| {
        let plugin = tool["name"].as_str().and_then(tasks::plugin_of);
        plugin.is_none_or(|(id, _)| server.host.plugin_on(id))
    };
    let daily_on = server.host.plugin_on("daily");
    tools.extend(tasks::definitions(daily_on).into_iter().filter(on));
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
    // Desligado com o servidor no ar: nem a lista de vaults sai.
    if !server.host.plugin_on("agents") {
        return Ok(error_result(
            &server.host.message("mcp.error.agents_off", &[]),
        ));
    }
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
