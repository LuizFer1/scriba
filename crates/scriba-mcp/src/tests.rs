use std::path::{Path, PathBuf};

use scriba_core::vault::VaultPath;
use serde_json::{Value, json};

use crate::protocol::SUPPORTED_VERSIONS;
use crate::{Access, Host, Server, serve};

struct FakeHost;

impl Host for FakeHost {
    fn known_vaults(&self) -> Vec<PathBuf> {
        Vec::new()
    }
    fn access(&self, _: &Path) -> Access {
        Access::Off
    }
    fn index_cache(&self, _: &Path) -> Option<PathBuf> {
        None
    }
    fn changed(&self, _: &Path, _: &[PathBuf]) {}
    fn open(&self, _: &Path, _: &VaultPath, _: Option<u32>) -> Result<(), String> {
        Ok(())
    }
    fn message(&self, key: &str, _: &[(&str, &str)]) -> String {
        key.to_string()
    }
}

/// Envia as linhas e devolve as respostas já decodificadas.
fn run(lines: &[&str]) -> Vec<Value> {
    let mut server = Server::new(Box::new(FakeHost), None);
    let mut out = Vec::new();
    serve(lines.join("\n").as_bytes(), &mut out, &mut server).unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn init(version: &str) -> String {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":version}})
        .to_string()
}

#[test]
fn handshake_then_tools_list() {
    let list = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;
    let replies = run(&[
        &init("2025-11-25"),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        list,
    ]);
    assert_eq!(replies.len(), 2);
    let result = &replies[0]["result"];
    assert_eq!(result["capabilities"], json!({"tools": {}}));
    assert_eq!(result["serverInfo"]["name"], "scriba");
    assert_eq!(result["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(replies[1]["result"]["tools"].is_array());
}

#[test]
fn supported_version_is_echoed_and_unknown_gets_ours() {
    let old = SUPPORTED_VERSIONS[SUPPORTED_VERSIONS.len() - 1];
    let replies = run(&[&init(old), &init("1900-01-01")]);
    assert_eq!(replies[0]["result"]["protocolVersion"], old);
    assert_eq!(
        replies[1]["result"]["protocolVersion"],
        SUPPORTED_VERSIONS[0]
    );
}

#[test]
fn unknown_method_keeps_the_id() {
    let replies = run(&[r#"{"jsonrpc":"2.0","id":"abc","method":"nope"}"#]);
    assert_eq!(replies[0]["error"]["code"], -32601);
    assert_eq!(replies[0]["id"], "abc");
}

#[test]
fn invalid_json_is_answered_and_loop_continues() {
    let replies = run(&["{not json", r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#]);
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[0]["id"], Value::Null);
    assert_eq!(replies[1]["result"], json!({}));
}

#[test]
fn notifications_get_no_reply() {
    let replies = run(&[
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","method":"nope"}"#,
    ]);
    assert!(replies.is_empty());
}

#[test]
fn invalid_request_and_missing_params() {
    let replies = run(&[
        r#"{"jsonrpc":"2.0","id":1}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{}}"#,
    ]);
    assert_eq!(replies[0]["error"]["code"], -32600);
    assert_eq!(replies[1]["error"]["code"], -32602);
}

#[test]
fn calling_an_unknown_tool_is_invalid_params() {
    let call = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"ghost","arguments":{}}}"#;
    let replies = run(&[call]);
    assert_eq!(replies[0]["error"]["code"], -32602);
    assert_eq!(replies[0]["id"], 3);
}
