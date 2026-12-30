//! O catálogo no aplicativo, com um servidor de verdade nesta máquina e uma
//! chave descartável.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Cursor, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use scriba_app::plugins::{is_on, turn_on};
use scriba_app::settings_page::SettingsView;
use scriba_community::catalog::hash;
use scriba_community::records::package_file;
use scriba_community::{Failure, LoadError};
use scriba_core::update::Version;
use scriba_core::update::sign::{Purpose, SecretKey};
use scriba_plugin_community::{install_published, use_catalog};
use serde_json::{Value, json};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::blocks::{MIRROR, click, mirror, open_with};
use super::*;

const NOTE: [(&str, &str); 1] = [("a.md", "a")];

type Files = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

/// Um catálogo publicado em `http://127.0.0.1`.
struct Server {
    url: String,
    files: Files,
    asked: Arc<Mutex<Vec<String>>>,
    number: u64,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (files, asked) = (Files::default(), Arc::<Mutex<Vec<String>>>::default());
        let (served, seen) = (files.clone(), asked.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(&stream).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let name = first.split(' ').nth(1).unwrap()[1..].to_owned();
                let content = served.lock().unwrap().get(&name).cloned();
                seen.lock().unwrap().push(name);
                let status = if content.is_some() {
                    "200 OK"
                } else {
                    "404 Not Found"
                };
                let content = content.unwrap_or_default();
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    content.len()
                );
                stream.write_all(head.as_bytes()).ok();
                stream.write_all(&content).ok();
            }
        });
        Self {
            url,
            files,
            asked,
            number: 0,
        }
    }

    /// O aplicativo aberto depois disto usa este catálogo.
    fn choose(&self, cx: &TestAppContext) {
        let (url, public) = (self.url.clone(), key().public());
        cx.update(|cx| use_catalog(url, public, cx));
    }

    fn put(&self, name: &str, content: Vec<u8>) {
        self.files.lock().unwrap().insert(name.to_owned(), content);
    }

    fn asked(&self, name: &str) -> usize {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|it| *it == name).count()
    }

    /// Publica o espelho nesta versão, e bloqueia as de `blocked`.
    fn publish(&mut self, config: &Config, version: &str, permissions: &str, blocked: &[&str]) {
        let (manifest, zip) = packed(config, version, permissions);
        let package = json!({ "size": zip.len(), "sha256": hash(&zip) });
        self.put(&format!("{MIRROR}-{version}.zip"), zip);
        self.index(
            json!([{ "manifest": manifest, "package": package }]),
            blocked,
        );
    }

    fn index(&mut self, plugins: Value, blocked: &[&str]) {
        self.number += 1;
        let index = index(self.number, plugins, blocked);
        self.put("index.signed", index);
    }
}

fn index(number: u64, plugins: Value, blocked: &[&str]) -> Vec<u8> {
    let expires = jiff::Timestamp::now() + jiff::ToSpan::hours(24 * 30);
    let mut index = json!({
        "number": number, "expires": expires.to_string(), "plugins": plugins,
    });
    if !blocked.is_empty() {
        index["blocked"] =
            json!([{ "id": MIRROR, "versions": blocked, "why": { "en": "Lê demais" } }]);
    }
    let text = index.to_string();
    let signature = key().sign_as(Purpose::Catalog, "index", text.as_bytes());
    format!("{}{text}", signature.unwrap()).into_bytes()
}

fn key() -> SecretKey {
    SecretKey::from_seed([9; 32])
}

/// O espelho escrito na pasta de `config`, noutra versão e num `.zip`.
fn packed(config: &Config, version: &str, permissions: &str) -> (Value, Vec<u8>) {
    let folder = config.folder(MIRROR);
    let manifest = std::fs::read(folder.join("manifest.json")).unwrap();
    let mut manifest: Value = serde_json::from_slice(&manifest).unwrap();
    manifest["version"] = json!(version);
    manifest["permissions"] = serde_json::from_str(&format!("[{permissions}]")).unwrap();
    let wasm = std::fs::read(folder.join("plugin.wasm")).unwrap();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [
        ("manifest.json", manifest.to_string().into_bytes()),
        ("plugin.wasm", wasm),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&content).unwrap();
    }
    (manifest, zip.finish().unwrap().into_inner())
}

/// Uma configuração com o espelho 1.0.0 instalado do catálogo.
fn from_catalog(permissions: &str) -> Config {
    let mut config = mirror(permissions);
    let (_, zip) = packed(&config, "1.0.0", permissions);
    let file = package_file(config.dir.path(), MIRROR, &Version::new(1, 0, 0));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, zip).unwrap();
    config.records.plugins.get_mut(MIRROR).unwrap().origin = Origin::Catalog;
    config
}

fn open<'a>(
    config: &Config,
    server: &Server,
    cx: &'a mut TestAppContext,
) -> (TempDir, Shell, &'a mut VisualTestContext) {
    server.choose(cx);
    open_with(config, cx, &NOTE)
}

fn look(cx: &mut VisualTestContext) {
    let community = plugins(cx);
    community.update(cx, |community, cx| community.look(cx));
    until(cx, |cx| {
        plugins(cx).read_with(cx, |community, _| !community.is_looking())
    });
}

fn open_tab(shell: &Shell, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_settings(SettingsView::show_community_plugins, window, cx);
        });
    });
    settle(cx);
}

fn has(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

/// A versão carregada.
fn running(cx: &mut VisualTestContext) -> Option<String> {
    plugins(cx).read_with(cx, |community, _| {
        let loaded = community.loaded(MIRROR)?;
        Some(loaded.package.manifest.version.to_string())
    })
}

fn is_blocked(cx: &mut VisualTestContext) -> bool {
    plugins(cx).read_with(cx, |community, _| {
        matches!(community.refused(MIRROR), Some(LoadError::Blocked(_)))
    })
}

#[gpui_kit::test]
fn nothing_is_asked_before_it_is_needed(cx: &mut TestAppContext) {
    let mut server = Server::start();
    // Instalado de uma pasta: o catálogo não tem nada a dizer sobre ele.
    let config = mirror("");
    server.publish(&config, "1.0.0", "", &[]);
    let (_dir, shell, cx) = open(&config, &server, cx);
    cx.executor()
        .advance_clock(Duration::from_secs(7 * 60 * 60));
    settle(cx);
    assert_eq!(server.asked("index.signed"), 0);
    open_tab(&shell, cx);
    until(cx, |cx| {
        plugins(cx).read_with(cx, |community, _| community.catalog().is_some())
    });
    assert_eq!(server.asked("index.signed"), 1);
}

#[gpui_kit::test]
fn a_published_plugin_installs_after_the_question(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let mut config = mirror("");
    config.records.plugins.clear();
    config.on.clear();
    server.publish(&config, "1.2.0", "\"notes:read\"", &[]);
    let (_dir, _shell, cx) = open(&config, &server, cx);
    look(cx);
    cx.update(|_, cx| install_published(MIRROR, cx));
    until(cx, |cx| has(cx, "plugin-install"));
    assert!(has(cx, "plugin-may-read"));
    // Nada se baixa antes da resposta.
    assert_eq!(server.asked("espelho-1.2.0.zip"), 0);
    click(cx, "plugin-install-ok");
    until(cx, |cx| running(cx).as_deref() == Some("1.2.0"));
    let record = Records::load(config.dir.path()).plugins.remove(MIRROR);
    assert_eq!(record.unwrap().origin, Origin::Catalog);
    assert!(cx.update(|_, cx| is_on(cx, "community.espelho")));
}

#[gpui_kit::test]
fn an_altered_package_leaves_nothing_behind(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let mut config = mirror("");
    config.records.plugins.clear();
    server.publish(&config, "1.2.0", "", &[]);
    let (_, other) = packed(&config, "1.2.0", "\"notes:write\"");
    server.put("espelho-1.2.0.zip", other);
    let (_dir, _shell, cx) = open(&config, &server, cx);
    look(cx);
    cx.update(|_, cx| install_published(MIRROR, cx));
    until(cx, |cx| has(cx, "plugin-install"));
    click(cx, "plugin-install-ok");
    until(cx, |cx| has(cx, "plugin-not-from-catalog"));
    assert!(Records::load(config.dir.path()).plugins.is_empty());
    assert!(!config.dir.path().join("plugins").exists());
}

#[gpui_kit::test]
fn a_version_that_asks_for_nothing_more_arrives_by_itself(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let mut config = from_catalog("\"notes:read\"");
    let record = config.records.plugins.get_mut(MIRROR).unwrap();
    record.options.insert("x".into(), json!(1));
    server.publish(&config, "1.1.0", "\"notes:read\"", &[]);
    let (_dir, _shell, cx) = open(&config, &server, cx);
    // Com um do catálogo, a consulta vem ao abrir.
    until(cx, |cx| running(cx).as_deref() == Some("1.1.0"));
    let record = Records::load(config.dir.path())
        .plugins
        .remove(MIRROR)
        .unwrap();
    assert_eq!(record.version, Version::new(1, 1, 0));
    assert!(record.options.contains_key("x"));
    let old = package_file(config.dir.path(), MIRROR, &Version::new(1, 0, 0));
    assert!(!old.exists());
    // E de novo a cada seis horas.
    let before = server.asked("index.signed");
    server.publish(&config, "1.1.1", "", &[]);
    cx.executor()
        .advance_clock(Duration::from_secs(6 * 60 * 60 + 1));
    until(cx, |cx| running(cx).as_deref() == Some("1.1.1"));
    assert_eq!(server.asked("index.signed"), before + 1);
}

#[gpui_kit::test]
fn a_version_that_wants_more_waits_with_the_old_one_working(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    server.publish(&config, "2.0.0", "\"notes:read\"", &[]);
    let (_dir, shell, cx) = open(&config, &server, cx);
    look(cx);
    assert_eq!(running(cx).as_deref(), Some("1.0.0"));
    assert_eq!(server.asked("espelho-2.0.0.zip"), 0);
    open_tab(&shell, cx);
    click(cx, "community-review");
    until(cx, |cx| has(cx, "plugin-asks-more"));
    assert!(has(cx, "plugin-may-read"));
    click(cx, "plugin-allow-cancel");
    assert_eq!(running(cx).as_deref(), Some("1.0.0"));
    click(cx, "community-review");
    until(cx, |cx| has(cx, "plugin-asks-more"));
    click(cx, "plugin-allow-ok");
    until(cx, |cx| running(cx).as_deref() == Some("2.0.0"));
}

#[gpui_kit::test]
fn a_blocked_version_stops_and_stays_stopped(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    server.publish(&config, "1.0.0", "", &[]);
    let (_dir, _shell, cx) = open(&config, &server, cx);
    look(cx);
    assert_eq!(running(cx).as_deref(), Some("1.0.0"));
    server.publish(&config, "1.0.0", "", &["1.0.0"]);
    look(cx);
    assert!(is_blocked(cx) && running(cx).is_none());
    assert!(has(cx, "plugin-blocked"));
    cx.update(|_, cx| turn_on(cx, "community.espelho"));
    settle(cx);
    let start = call(cx, MIRROR, Message::Start);
    assert!(matches!(start, Err(Failure::Stopped)));
    // Ler de novo também não o traz de volta.
    plugins(cx).update(cx, |community, cx| community.load(cx));
    settle(cx);
    until(cx, is_blocked);
    // Um bloqueio retirado o traz de volta.
    server.publish(&config, "1.0.0", "", &[]);
    look(cx);
    until(cx, |cx| running(cx).as_deref() == Some("1.0.0"));
    // Se volta, a correção chega sozinha.
    server.publish(&config, "1.0.0", "", &["1.0.0"]);
    look(cx);
    assert!(is_blocked(cx));
    server.publish(&config, "1.0.1", "", &["1.0.0"]);
    look(cx);
    until(cx, |cx| running(cx).as_deref() == Some("1.0.1"));
}

/// Sem internet, vale o último índice que se viu.
#[gpui_kit::test]
fn a_block_holds_without_the_internet(cx: &mut TestAppContext) {
    let server = Server::start();
    let config = from_catalog("");
    let kept = index(7, json!([]), &["1.0.0"]);
    std::fs::write(config.dir.path().join("catalog.signed"), kept).unwrap();
    let dir = vault(&NOTE);
    server.choose(cx);
    let (_shell, cx) = config.open(cx, dir.path());
    until(cx, is_blocked);
    look(cx);
    assert!(is_blocked(cx) && running(cx).is_none());
}

/// Faz `act` assim que `when` vale, antes de qualquer resposta chegar.
fn as_soon_as(
    cx: &mut VisualTestContext,
    when: impl Fn(&Community) -> bool + 'static,
    act: impl Fn(&mut Community, &mut gpui_kit::Context<Community>) + 'static,
) {
    let community = plugins(cx);
    let done = std::cell::Cell::new(false);
    cx.update(|_, cx| {
        cx.observe(&community, move |community, cx| {
            if !done.get() && when(community.read(cx)) {
                done.set(true);
                community.update(cx, |community, cx| act(community, cx));
            }
        })
        .detach();
    });
}

#[gpui_kit::test]
fn what_arrives_after_uninstalling_is_thrown_away(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    let (_dir, _shell, cx) = open(&config, &server, cx);
    server.publish(&config, "1.1.0", "", &[]);
    as_soon_as(
        cx,
        |community| community.is_fetching(MIRROR),
        |community, cx| community.uninstall(MIRROR, cx),
    );
    look(cx);
    until(cx, |cx| {
        plugins(cx).read_with(cx, |community, _| !community.is_fetching(MIRROR))
    });
    assert_eq!(server.asked("espelho-1.1.0.zip"), 1);
    assert!(Records::load(config.dir.path()).plugins.is_empty());
    assert!(!config.dir.path().join("plugins").join(MIRROR).exists());
}

#[gpui_kit::test]
fn an_index_that_arrives_after_turning_all_off_loads_nothing(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    let (_dir, _shell, cx) = open(&config, &server, cx);
    server.publish(&config, "1.1.0", "", &[]);
    as_soon_as(cx, Community::is_looking, |community, cx| {
        community.allow(false, cx);
    });
    look(cx);
    settle(cx);
    assert_eq!(running(cx), None);
    assert_eq!(server.asked("espelho-1.1.0.zip"), 0);
}
