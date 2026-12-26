//! JSON-RPC 2.0 sobre stdio: uma mensagem por linha, UTF-8.
//! Só o protocolo vai ao stdout; diagnóstico vai ao stderr.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

use crate::{Server, tools};

/// Revisões do MCP com aperto de mão `initialize`, da mais recente à mais antiga.
/// Fonte: https://modelcontextprotocol.io/specification/versioning e
/// https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle
/// (consultadas em 2026-12-17). A revisão atual, 2026-07-28, é sem estado e
/// dispensa `initialize`; um servidor que fala `initialize` atende o modo legado.
pub const SUPPORTED_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

pub struct RpcError {
    code: i64,
    message: String,
}

impl RpcError {
    pub fn params(message: impl Into<String>) -> Self {
        Self {
            code: INVALID_PARAMS,
            message: message.into(),
        }
    }

    fn new(code: i64, message: &str) -> Self {
        Self {
            code,
            message: message.to_string(),
        }
    }
}

/// Lê linhas até o fim da entrada, respondendo uma linha por requisição.
pub fn serve(input: impl BufRead, mut output: impl Write, server: &mut Server) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        // Alguns clientes (o PowerShell do Windows) põem um BOM UTF-8 no começo.
        let line = line.trim_start_matches('\u{feff}');
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle_line(line, server) {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn handle_line(line: &str, server: &mut Server) -> Option<String> {
    let reply = match serde_json::from_str::<Value>(line) {
        Err(_) => Some(error_reply(
            &Value::Null,
            RpcError::new(PARSE_ERROR, "Parse error"),
        )),
        Ok(message) => handle_message(&message, server),
    };
    reply.map(|value| value.to_string())
}

fn handle_message(message: &Value, server: &mut Server) -> Option<Value> {
    let id = message.get("id").cloned();
    let method = message.get("method").and_then(Value::as_str);
    let (Some(method), true) = (method, message.is_object()) else {
        let error = RpcError::new(INVALID_REQUEST, "Invalid Request");
        return Some(error_reply(&id.unwrap_or(Value::Null), error));
    };
    // Notificação (sem id) nunca é respondida, nem com erro.
    let id = id?;
    let params = message.get("params").unwrap_or(&Value::Null);
    Some(match dispatch(method, params, server) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => error_reply(&id, error),
    })
}

fn error_reply(id: &Value, error: RpcError) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": error.code, "message": error.message } })
}

fn dispatch(method: &str, params: &Value, server: &mut Server) -> Result<Value, RpcError> {
    match method {
        "initialize" => initialize(params),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::list(server) })),
        "tools/call" => call_tool(params, server),
        _ => Err(RpcError::new(METHOD_NOT_FOUND, "Method not found")),
    }
}

/// Ecoa a revisão pedida se suportada; senão responde com a mais recente nossa.
fn initialize(params: &Value) -> Result<Value, RpcError> {
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::params("Missing protocolVersion"))?;
    let version = SUPPORTED_VERSIONS
        .iter()
        .find(|v| **v == requested)
        .unwrap_or(&SUPPORTED_VERSIONS[0]);
    Ok(json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "scriba", "version": env!("CARGO_PKG_VERSION") },
    }))
}

fn call_tool(params: &Value, server: &mut Server) -> Result<Value, RpcError> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::params("Missing tool name"))?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    tools::call(server, name, &args)
}
