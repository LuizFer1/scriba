//! Um catálogo publicado num servidor de verdade nesta máquina, assinado com uma
//! chave descartável.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Cursor, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use scriba_app::settings_page::SettingsView;
use scriba_community::catalog::hash;
use scriba_community::records::package_file;
use scriba_core::update::Version;
use scriba_core::update::sign::{Purpose, SecretKey};
use scriba_plugin_community::use_catalog;
use serde_json::{Value, json};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::blocks::{MIRROR, mirror, open_with};
use super::*;

pub const NOTE: [(&str, &str); 1] = [("a.md", "a")];
pub const README: &str = "# Espelho\n\nMostra o que recebe.\n";

type Files = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

/// Um catálogo publicado em `http://127.0.0.1`.
pub struct Server {
    url: String,
    files: Files,
    asked: Arc<Mutex<Vec<String>>>,
    number: u64,
}

impl Server {
    pub fn start() -> Self {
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
    pub fn choose(&self, cx: &TestAppContext) {
        let (url, public) = (self.url.clone(), key().public());
        cx.update(|cx| use_catalog(url, public, cx));
    }

    pub fn put(&self, name: &str, content: Vec<u8>) {
        self.files.lock().unwrap().insert(name.to_owned(), content);
    }

    pub fn asked(&self, name: &str) -> usize {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|it| *it == name).count()
    }

    /// Publica o espelho nesta versão, e bloqueia as de `blocked`.
    pub fn publish(&mut self, config: &Config, version: &str, permissions: &str, blocked: &[&str]) {
        let entry = self.entry(config, version, permissions);
        self.index(json!([entry]), blocked);
    }

    /// Põe o pacote e o README do espelho no servidor, e diz o que o índice traz
    /// sobre ele.
    pub fn entry(&self, config: &Config, version: &str, permissions: &str) -> Value {
        let (manifest, zip) = packed(config, version, permissions);
        let readme = README.as_bytes().to_vec();
        let asset = |content: &[u8]| json!({ "size": content.len(), "sha256": hash(content) });
        let entry = json!({
            "manifest": manifest, "package": asset(&zip), "readme": asset(&readme),
        });
        self.put(&format!("{MIRROR}-{version}.zip"), zip);
        self.put(&format!("{MIRROR}-{version}.md"), readme);
        entry
    }

    pub fn index(&mut self, plugins: Value, blocked: &[&str]) {
        self.number += 1;
        let index = index(self.number, 30, plugins, blocked);
        self.put("index.signed", index);
    }
}

/// O índice assinado, que vale por `days` dias.
pub fn index(number: u64, days: i64, plugins: Value, blocked: &[&str]) -> Vec<u8> {
    let expires = jiff::Timestamp::now() + jiff::ToSpan::hours(24 * days);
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

pub fn key() -> SecretKey {
    SecretKey::from_seed([9; 32])
}

/// O espelho escrito na pasta de `config`, noutra versão e num `.zip`.
pub fn packed(config: &Config, version: &str, permissions: &str) -> (Value, Vec<u8>) {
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
pub fn from_catalog(permissions: &str) -> Config {
    let mut config = mirror(permissions);
    let (_, zip) = packed(&config, "1.0.0", permissions);
    let file = package_file(config.dir.path(), MIRROR, &Version::new(1, 0, 0));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, zip).unwrap();
    config.records.plugins.get_mut(MIRROR).unwrap().origin = Origin::Catalog;
    config
}

pub fn open_from<'a>(
    config: &Config,
    server: &Server,
    cx: &'a mut TestAppContext,
) -> (TempDir, Shell, &'a mut VisualTestContext) {
    server.choose(cx);
    open_with(config, cx, &NOTE)
}

pub fn look(cx: &mut VisualTestContext) {
    let community = plugins(cx);
    community.update(cx, |community, cx| community.look(cx));
    until(cx, |cx| {
        plugins(cx).read_with(cx, |community, _| !community.is_looking())
    });
}

pub fn open_tab(shell: &Shell, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_settings(SettingsView::show_community_plugins, window, cx);
        });
    });
    settle(cx);
}

pub fn has(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

/// A versão carregada.
pub fn running(cx: &mut VisualTestContext) -> Option<String> {
    plugins(cx).read_with(cx, |community, _| {
        let loaded = community.loaded(MIRROR)?;
        Some(loaded.package.manifest.version.to_string())
    })
}
