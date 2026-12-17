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
    fn trash(&self, _: &Path) -> Result<(), String> {
        Err("no trash".into())
    }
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
fn a_utf8_bom_before_the_first_message_is_ignored() {
    let first = format!("\u{feff}{}", init("2025-06-18"));
    let replies = run(&[&first]);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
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

// --- acesso, escolha do vault e guarda de caminhos ---

struct AccessHost(Vec<(PathBuf, Access)>);

impl Host for AccessHost {
    fn known_vaults(&self) -> Vec<PathBuf> {
        self.0.iter().map(|(p, _)| p.clone()).collect()
    }
    fn access(&self, vault: &Path) -> Access {
        self.0
            .iter()
            .find(|(p, _)| p == vault)
            .map_or(Access::Off, |(_, a)| *a)
    }
    fn index_cache(&self, _: &Path) -> Option<PathBuf> {
        None
    }
    fn changed(&self, _: &Path, _: &[PathBuf]) {}
    fn trash(&self, _: &Path) -> Result<(), String> {
        Err("no trash".into())
    }
    fn open(&self, _: &Path, _: &VaultPath, _: Option<u32>) -> Result<(), String> {
        Ok(())
    }
    fn message(&self, key: &str, _: &[(&str, &str)]) -> String {
        key.to_string()
    }
}

fn server(vaults: &[(&str, Access)], fixed: Option<&str>) -> Server {
    let list = vaults.iter().map(|(n, a)| (PathBuf::from(n), *a)).collect();
    Server::new(Box::new(AccessHost(list)), fixed.map(String::from))
}

fn vault_arg(v: &str) -> Value {
    json!({ "vault": v })
}

#[test]
fn access_levels_gate_reads_and_writes() {
    let s = server(
        &[
            ("off", Access::Off),
            ("ro", Access::Read),
            ("rw", Access::Write),
        ],
        None,
    );
    assert_eq!(
        s.resolve(&vault_arg("off"), false),
        Err("mcp.error.access_off".into())
    );
    assert_eq!(s.resolve(&vault_arg("ro"), false), Ok(PathBuf::from("ro")));
    assert_eq!(
        s.resolve(&vault_arg("ro"), true),
        Err("mcp.error.read_only".into())
    );
    assert_eq!(s.resolve(&vault_arg("rw"), true), Ok(PathBuf::from("rw")));
    assert_eq!(
        s.resolve(&json!({}), false),
        Err("mcp.error.vault_required".into())
    );
    assert_eq!(
        s.resolve(&vault_arg("zz"), false),
        Err("mcp.error.vault_unknown".into())
    );
}

#[test]
fn fixed_vault_by_name_and_by_path() {
    for fixed in ["notes", "base/notes"] {
        let s = server(
            &[("base/notes", Access::Write), ("other", Access::Write)],
            Some(fixed),
        );
        assert_eq!(s.resolve(&json!({}), true), Ok(PathBuf::from("base/notes")));
        assert_eq!(
            s.resolve(&vault_arg("notes"), true),
            Ok(PathBuf::from("base/notes"))
        );
        assert_eq!(
            s.resolve(&vault_arg("other"), true),
            Err("mcp.error.vault_fixed".into())
        );
    }
    let s = server(&[("a", Access::Write)], Some("ghost"));
    assert_eq!(
        s.resolve(&json!({}), false),
        Err("mcp.error.vault_unknown".into())
    );
}

#[test]
fn path_guard_refuses_escapes_hidden_and_non_notes() {
    let s = server(&[], None);
    let mut bad_paths = vec!["../x.md", "/x.md", ".scriba/x.md", "a/.obsidian/b.md"];
    if cfg!(windows) {
        // Letra de unidade e `\` só são recusados no Windows.
        bad_paths.push("C:\\x.md");
    }
    for bad in bad_paths {
        assert_eq!(
            s.note_path(bad).err(),
            Some("mcp.error.path_invalid".into()),
            "{bad}"
        );
    }
    assert_eq!(
        s.note_path("x.png").err(),
        Some("mcp.error.not_note".into())
    );
    assert!(s.vault_path("x.png").is_ok());
    assert!(s.note_path("a/b.md").is_ok());
}

#[test]
fn writes_above_one_mib_are_refused() {
    let s = server(&[], None);
    assert!(
        s.check_write_size(&"a".repeat(crate::access::MAX_WRITE))
            .is_ok()
    );
    let big = "a".repeat(crate::access::MAX_WRITE + 1);
    assert_eq!(s.check_write_size(&big), Err("mcp.error.too_large".into()));
}

fn call_list(s: Server, args: Value) -> Value {
    let mut s = s;
    let msg = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":"list_vaults","arguments":args}});
    let mut out = Vec::new();
    serve(msg.to_string().as_bytes(), &mut out, &mut s).unwrap();
    serde_json::from_slice(&out).unwrap()
}

#[test]
fn list_vaults_hides_off_vaults() {
    let s = server(
        &[
            ("off", Access::Off),
            ("ro", Access::Read),
            ("rw", Access::Write),
        ],
        None,
    );
    let reply = call_list(s, json!({}));
    let text = reply["result"]["content"][0]["text"].as_str().unwrap();
    let list: Value = serde_json::from_str(text).unwrap();
    let names: Vec<_> = list["vaults"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].clone())
        .collect();
    assert_eq!(names, [json!("ro"), json!("rw")]);
    assert_eq!(list["vaults"][0]["access"], "read");
}

#[test]
fn list_vaults_with_fixed_vault_lists_only_it_and_honors_off() {
    let s = server(&[("a", Access::Write), ("b", Access::Read)], Some("b"));
    let reply = call_list(s, json!({}));
    let text = reply["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(text).unwrap()["vaults"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let off = call_list(server(&[("b", Access::Off)], Some("b")), json!({}));
    assert_eq!(off["result"]["isError"], true);
    assert_eq!(off["result"]["content"][0]["text"], "mcp.error.access_off");
}
