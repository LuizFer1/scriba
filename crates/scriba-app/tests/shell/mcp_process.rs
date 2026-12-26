//! `scriba mcp` como processo: sem janela e sem arquivos de instância (M1, M2).

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use scriba_app::settings::{AgentAccess, Settings};
use scriba_shell::testing::pt_br_settings;
use serde_json::{Value, json};
use tempfile::TempDir;

/// `scriba mcp` sobre a pasta de configuração `config`.
fn scriba_mcp(config: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_scriba"));
    command
        .arg("mcp")
        .env("SCRIBA_CONFIG_DIR", config)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// O servidor no ar: um pedido por linha, uma resposta por linha.
struct Server {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Server {
    fn start(config: &Path) -> Self {
        let mut child = scriba_mcp(config).spawn().unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            input,
            output,
        }
    }

    fn ask(&mut self, request: Value) -> Value {
        writeln!(self.input, "{request}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    /// Fecha a entrada e espera o processo sair bem.
    fn finish(mut self) {
        drop(self.input);
        assert!(self.child.wait().unwrap().success());
    }
}

/// Grava em `config` as configurações com o plugin `id` desligado.
fn save_without(config: &Path, id: &str, mut settings: Settings) {
    settings.plugins.insert(id.to_owned(), false);
    settings.save(config).unwrap();
}

#[test]
fn mcp_serves_stdio_without_claiming_the_instance() {
    let config = TempDir::new().unwrap();
    let vault = TempDir::new().unwrap();
    let mut server = Server::start(config.path());
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}});
    assert!(server.ask(init)["result"]["serverInfo"].is_object());
    let list = server.ask(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    assert!(!list["result"]["tools"].as_array().unwrap().is_empty());
    let call = server.ask(
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
        "name":"list_notes","arguments":{"vault":vault.path()}}}),
    );
    assert_eq!(call["result"]["isError"], true);
    server.finish();
    assert!(!config.path().join("instance.lock").exists());
    assert!(!config.path().join("instance.port").exists());
}

/// O que `scriba mcp` lista com o plugin `id` desligado nas configurações.
fn tools_without(id: &str) -> String {
    let config = TempDir::new().unwrap();
    save_without(config.path(), id, Settings::default());
    let mut child = scriba_mcp(config.path()).spawn().unwrap();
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

/// A saída padrão é do protocolo: a recusa vai só para o erro padrão.
#[test]
fn mcp_refuses_to_start_when_agents_are_off() {
    let config = TempDir::new().unwrap();
    save_without(config.path(), "agents", pt_br_settings());
    let output = scriba_mcp(config.path())
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{:?}", output.stdout);
    let error = String::from_utf8(output.stderr).unwrap();
    let sentence = "O plugin Agentes de IA está desligado nas configurações do Scriba.";
    assert!(error.contains(sentence), "{error}");
}

#[test]
fn turning_agents_off_silences_the_running_server() {
    let config = TempDir::new().unwrap();
    let vault = TempDir::new().unwrap();
    std::fs::write(vault.path().join("a.md"), "corpo").unwrap();
    let mut settings = pt_br_settings();
    settings.set_access(vault.path(), AgentAccess::Read);
    settings.save(config.path()).unwrap();
    let mut server = Server::start(config.path());
    let read = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
        "name":"read_note","arguments":{"vault":vault.path(),"path":"a.md"}}});
    let open = server.ask(read.clone());
    assert_eq!(open["result"]["isError"], false, "{open}");

    save_without(config.path(), "agents", settings);
    let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
        "name":"list_vaults","arguments":{}}});
    for request in [read, list] {
        let closed = server.ask(request);
        assert_eq!(closed["result"]["isError"], true, "{closed}");
        let text = closed["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.starts_with("O plugin Agentes de IA está desligado"),
            "{text}"
        );
    }
    server.finish();
}
