//! Registro e despacho das ferramentas. Cada grupo ganha seu arquivo.

mod vaults;

use serde_json::{Value, json};

use crate::Server;
use crate::protocol::RpcError;

/// Definições (`name`, `description`, `inputSchema`) das ferramentas.
pub fn list() -> Vec<Value> {
    vec![vaults::definition()]
}

/// Resultado de falha de ferramenta: não é erro JSON-RPC (`isError`).
#[allow(dead_code)] // usado pelas ferramentas das próximas tarefas
pub fn error_result(text: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": true })
}

/// Resultado de sucesso com texto.
pub fn ok_result(text: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": false })
}

pub fn call(server: &mut Server, name: &str, args: &Value) -> Result<Value, RpcError> {
    match name {
        "list_vaults" => Ok(vaults::call(server, args)),
        _ => Err(RpcError::params(format!("Unknown tool: {name}"))),
    }
}
