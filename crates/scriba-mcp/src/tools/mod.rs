//! Registro e despacho das ferramentas. Cada grupo ganha seu arquivo.

use serde_json::{Value, json};

use crate::Server;
use crate::protocol::RpcError;

/// Definições (`name`, `description`, `inputSchema`) das ferramentas.
pub fn list() -> Vec<Value> {
    Vec::new()
}

/// Resultado de falha de ferramenta: não é erro JSON-RPC (`isError`).
#[allow(dead_code)] // usado pelas ferramentas das próximas tarefas
pub fn error_result(text: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": true })
}

pub fn call(_server: &mut Server, name: &str, _args: &Value) -> Result<Value, RpcError> {
    Err(RpcError::params(format!("Unknown tool: {name}")))
}
