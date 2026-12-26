//! `scriba mcp` como processo: sem janela e sem arquivos de instância (M1, M2).

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use scriba_app::settings::Settings;
use tempfile::TempDir;

#[test]
fn mcp_serves_stdio_without_claiming_the_instance() {
    let config = TempDir::new().unwrap();
    let vault = TempDir::new().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_scriba"))
        .arg("mcp")
        .env("SCRIBA_CONFIG_DIR", config.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |request: serde_json::Value| -> serde_json::Value {
        writeln!(input, "{request}").unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    let init = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}});
    assert!(ask(init)["result"]["serverInfo"].is_object());
    let list = ask(serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    assert!(!list["result"]["tools"].as_array().unwrap().is_empty());
    let call = ask(
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
        "name":"list_notes","arguments":{"vault":vault.path()}}}),
    );
    assert_eq!(call["result"]["isError"], true);
    drop(input);
    assert!(child.wait().unwrap().success());
    assert!(!config.path().join("instance.lock").exists());
    assert!(!config.path().join("instance.port").exists());
}

/// O que `scriba mcp` lista com o plugin `id` desligado nas configurações.
fn tools_without(id: &str) -> String {
    let config = TempDir::new().unwrap();
    let settings = Settings {
        plugins: [(id.to_owned(), false)].into(),
        ..Settings::default()
    };
    settings.save(config.path()).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_scriba"))
        .arg("mcp")
        .env("SCRIBA_CONFIG_DIR", config.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    writeln!(child.stdin.take().unwrap(), "{list}").unwrap();
    let output = child.wait_with_output().unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn lists(reply: &str, tool: &str) -> bool {
    reply.contains(&format!("\"name\":\"{tool}\""))
}

#[test]
fn mcp_hides_the_task_tools_when_the_plugin_is_off() {
    let reply = tools_without("tasks");
    assert!(lists(&reply, "daily_note"), "{reply}");
    for tool in ["list_tasks", "add_task", "set_task_status"] {
        assert!(!lists(&reply, tool), "{reply}");
    }
}

#[test]
fn mcp_hides_the_daily_note_when_the_plugin_is_off() {
    let reply = tools_without("daily");
    assert!(lists(&reply, "add_task"), "{reply}");
    assert!(!lists(&reply, "daily_note"), "{reply}");
}
