//! O catálogo, com um servidor de mentira e uma chave descartável: o que se
//! aceita dele, e o que se recusa antes de gravar qualquer coisa.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{self, Cursor, Write};
use std::path::Path;

use jiff::{Timestamp, ToSpan};
use scriba_community::catalog::{Catalog, CatalogError, Source, hash};
use scriba_community::{LoadError, Origin, Record, Surroundings};
use scriba_core::update::sign::{Purpose, SecretKey};
use scriba_core::update::{Fetch, Response, Version};
use serde_json::{Value, json};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const AROUND: Surroundings = Surroundings {
    block_taken: |_| false,
    keys_valid: |_| true,
};
const URL: &str = "https://catalogo.exemplo";

/// Só o bastante para o motor aceitar; a resposta é `{}`.
const EMPTY: &str = r#"(module
    (memory (export "memory") 1)
    (data (i32.const 65000) "{}")
    (func (export "scriba_alloc") (param i32) (result i32) i32.const 0)
    (func (export "scriba_call") (param i32 i32) (result i64) i64.const 0xfde800000002))"#;

#[derive(Default)]
struct Server {
    files: RefCell<BTreeMap<String, Vec<u8>>>,
    asked: RefCell<Vec<String>>,
}

impl Fetch for &Server {
    fn ask(&self, _: &str) -> io::Result<Response> {
        unreachable!("o catálogo não segue versões por redirecionamento")
    }

    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<Response> {
        let name = url.strip_prefix(URL).unwrap().trim_start_matches('/');
        self.asked.borrow_mut().push(name.to_owned());
        let files = self.files.borrow();
        let Some(content) = files.get(name) else {
            return Ok(status(404));
        };
        if content.len() as u64 > limit {
            return Err(io::Error::other("grande demais"));
        }
        out.write_all(content)?;
        Ok(status(200))
    }
}

fn status(status: u16) -> Response {
    Response {
        status,
        ..Response::default()
    }
}

fn secret() -> SecretKey {
    SecretKey::from_seed([9; 32])
}

fn now() -> Timestamp {
    "2027-01-10T12:00:00Z".parse().unwrap()
}

fn manifest(version: &str, permissions: &[&str]) -> Value {
    json!({
        "id": "prova", "version": version, "api": "1.0",
        "name": { "en": "Proof", "pt-BR": "Prova" }, "summary": { "en": "Proof" },
        "author": "x", "license": "MIT", "repository": "https://x.com",
        "permissions": permissions,
    })
}

fn zipped(manifest: &Value) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let wasm = wat::parse_str(EMPTY).unwrap();
    for (name, content) in [
        ("manifest.json", manifest.to_string().into_bytes()),
        ("plugin.wasm", wasm),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn asset(content: &[u8]) -> Value {
    json!({ "size": content.len(), "sha256": hash(content) })
}

fn index(number: u64, plugins: Value) -> Value {
    json!({ "number": number, "expires": "2027-02-01T00:00:00Z", "plugins": plugins })
}

fn signed(index: &Value, key: &SecretKey) -> Vec<u8> {
    let text = index.to_string();
    let signature = key
        .sign_as(Purpose::Catalog, "index", text.as_bytes())
        .unwrap();
    format!("{signature}{text}").into_bytes()
}

impl Server {
    fn put(&self, name: &str, content: Vec<u8>) {
        self.files.borrow_mut().insert(name.to_owned(), content);
    }

    fn index(&self, index: &Value) {
        self.put("index.signed", signed(index, &secret()));
    }

    /// Publica a `prova` nesta versão, no índice de número `number`.
    fn publish(&self, number: u64, version: &str, permissions: &[&str]) -> Value {
        let manifest = manifest(version, permissions);
        let package = zipped(&manifest);
        let readme = "# Prova".as_bytes();
        let index = index(
            number,
            json!([{ "manifest": manifest, "package": asset(&package), "readme": asset(readme) }]),
        );
        self.put(&format!("prova-{version}.zip"), package);
        self.put(&format!("prova-{version}.md"), readme.to_vec());
        self.index(&index);
        index
    }

    fn source(&self) -> Source<&Self> {
        Source {
            url: URL.to_owned(),
            key: secret().public(),
            fetch: self,
            around: AROUND,
        }
    }
}

fn refreshed(server: &Server, dir: &Path) -> Result<Catalog, CatalogError> {
    server.source().refresh(dir)
}

#[test]
fn a_signed_index_lists_the_plugins_and_is_kept() {
    let (server, dir) = (Server::default(), tempfile::tempdir().unwrap());
    assert!(server.source().saved(dir.path()).is_none());
    server.publish(4, "1.0.0", &["notes:read"]);
    let catalog = refreshed(&server, dir.path()).unwrap();
    let entry = &catalog.plugins["prova"];
    assert_eq!(entry.manifest.name.get("pt-BR"), "Prova");
    assert_eq!(server.source().readme(entry).unwrap(), "# Prova");
    let saved = server.source().saved(dir.path()).unwrap();
    assert_eq!((saved.number, saved.plugins.len()), (4, 1));
}

#[test]
fn an_index_that_is_not_the_catalogs_is_refused() {
    let (server, dir) = (Server::default(), tempfile::tempdir().unwrap());
    let good = server.publish(4, "1.0.0", &[]);
    let refused = |content: Vec<u8>| {
        server.put("index.signed", content);
        let refused = matches!(refreshed(&server, dir.path()), Err(CatalogError::Signature));
        refused && server.source().saved(dir.path()).is_none()
    };
    // De outra chave, mudado depois de assinado, sem assinatura.
    assert!(refused(signed(&good, &SecretKey::from_seed([1; 32]))));
    let mut changed = signed(&good, &secret());
    *changed.last_mut().unwrap() = b' ';
    assert!(refused(changed));
    assert!(refused(good.to_string().into_bytes()));
    // Bem assinado, mas como uma atualização do Scriba.
    let text = good.to_string();
    let signature = secret().sign("index", text.as_bytes()).unwrap();
    assert!(refused(format!("{signature}{text}").into_bytes()));
}

/// Quem está na rede não esconde um bloqueio repetindo um índice velho.
#[test]
fn the_number_never_goes_back() {
    let (server, dir) = (Server::default(), tempfile::tempdir().unwrap());
    server.publish(4, "1.0.0", &[]);
    let old = server.files.borrow()["index.signed"].clone();
    server.publish(5, "1.0.1", &[]);
    refreshed(&server, dir.path()).unwrap();
    server.put("index.signed", old);
    let result = refreshed(&server, dir.path());
    assert!(matches!(result, Err(CatalogError::Older)));
    assert_eq!(server.source().saved(dir.path()).unwrap().number, 5);
    // O mesmo de antes não é problema.
    server.publish(5, "1.0.1", &[]);
    refreshed(&server, dir.path()).unwrap();
}

#[test]
fn an_expired_index_still_blocks_but_installs_nothing() {
    let (server, dir) = (Server::default(), tempfile::tempdir().unwrap());
    let mut index = server.publish(4, "1.0.0", &[]);
    index["expires"] = json!("2027-01-01T00:00:00Z");
    index["blocked"] = json!([{ "id": "outro", "versions": ["1.0.0"], "why": { "en": "Bad" } }]);
    server.index(&index);
    let catalog = refreshed(&server, dir.path()).unwrap();
    assert!(!catalog.is_fresh(now()));
    let version = |text: &str| Version::parse(text).unwrap();
    assert_eq!(
        catalog
            .blocked("outro", &version("1.0.0"))
            .unwrap()
            .get("pt-BR"),
        "Bad"
    );
    assert!(catalog.blocked("outro", &version("1.0.1")).is_none());
    let result = server.source().download(&catalog, "prova", now());
    assert!(matches!(result, Err(CatalogError::Expired)));
    assert!(
        !server
            .asked
            .borrow()
            .iter()
            .any(|name| name.ends_with("zip"))
    );
    // Antes de vencer, serve; e um prazo longo demais não vale.
    assert!(catalog.is_fresh(now() - (24 * 15).hours()));
    index["expires"] = json!("2037-01-01T00:00:00Z");
    server.index(&index);
    assert!(!refreshed(&server, dir.path()).unwrap().is_fresh(now()));
}

/// Sem versões, vale para todas.
#[test]
fn a_blocked_plugin_is_not_offered() {
    let (server, dir) = (Server::default(), tempfile::tempdir().unwrap());
    let mut index = server.publish(4, "1.0.0", &[]);
    index["blocked"] = json!([{ "id": "prova", "why": { "en": "Bad" } }]);
    server.index(&index);
    let catalog = refreshed(&server, dir.path()).unwrap();
    assert!(catalog.blocked("prova", &Version::new(9, 9, 9)).is_some());
    let result = server.source().download(&catalog, "prova", now());
    assert!(matches!(result, Err(CatalogError::Blocked)));
}

#[test]
fn one_bad_entry_does_not_hide_the_others() {
    let (server, dir) = (Server::default(), tempfile::tempdir().unwrap());
    let mut index = server.publish(4, "1.0.0", &[]);
    let good = index["plugins"][0].clone();
    let mut newer = good.clone();
    newer["manifest"]["id"] = json!("novidade");
    newer["manifest"]["api"] = json!("7.0");
    newer["manifest"]["algo"] = json!("que ainda não existe");
    let mut wrong = good.clone();
    wrong["manifest"]["id"] = json!("X/../y");
    index["plugins"] = json!([wrong, 3, newer, good]);
    index["campo-novo"] = json!(true);
    server.index(&index);
    let catalog = refreshed(&server, dir.path()).unwrap();
    assert_eq!(catalog.plugins.keys().collect::<Vec<_>>(), ["prova"]);
    // O que pede um Scriba mais novo aparece, para a tela dizer por quê.
    let [newer] = &catalog.newer[..] else {
        panic!("{:?}", catalog.newer);
    };
    assert_eq!((newer.name.get("en"), newer.api.as_str()), ("Proof", "7.0"));
}

#[test]
fn an_installed_plugin_opens_and_the_version_before_goes_away() {
    let (server, dir) = (Server::default(), tempfile::tempdir().unwrap());
    let install = |number, version: &str| {
        server.publish(number, version, &["notes:read"]);
        let catalog = refreshed(&server, dir.path()).unwrap();
        let ready = server.source().download(&catalog, "prova", now()).unwrap();
        ready.keep(dir.path()).unwrap();
        Record::accepted(&ready.package.manifest, Origin::Catalog)
    };
    let first = install(1, "1.0.0");
    assert!(first.open("prova", dir.path(), AROUND).is_ok());
    // Até o registro mudar, a versão de antes continua abrindo.
    let second = install(2, "1.1.0");
    assert!(first.open("prova", dir.path(), AROUND).is_ok());
    second.clean("prova", dir.path());
    assert!(second.open("prova", dir.path(), AROUND).is_ok());
    assert!(matches!(
        first.open("prova", dir.path(), AROUND),
        Err(LoadError::Package(_))
    ));
}

#[test]
fn a_package_that_is_not_the_one_in_the_index_is_refused() {
    let (server, dir) = (Server::default(), tempfile::tempdir().unwrap());
    let index = server.publish(4, "1.0.0", &[]);
    let attempt = |index: &Value| {
        server.index(index);
        let catalog = refreshed(&server, dir.path()).unwrap();
        server
            .source()
            .download(&catalog, "prova", now())
            .err()
            .unwrap()
    };
    // Trocado no servidor, do mesmo tamanho.
    let mut package = server.files.borrow()["prova-1.0.0.zip"].clone();
    *package.last_mut().unwrap() ^= 1;
    server.put("prova-1.0.0.zip", package);
    assert!(matches!(attempt(&index), CatalogError::Altered));
    // Maior do que o índice diz.
    server.put("prova-1.0.0.zip", vec![0; 1 << 20]);
    assert!(!matches!(attempt(&index), CatalogError::Altered));
    // Conferido, mas o manifesto de dentro pede mais que o do índice.
    let greedy = zipped(&manifest("1.0.0", &["notes:write"]));
    let mut other = index.clone();
    other["plugins"][0]["package"] = asset(&greedy);
    server.put("prova-1.0.0.zip", greedy);
    assert!(matches!(attempt(&other), CatalogError::Altered));
    // E um que ninguém publicou.
    server.files.borrow_mut().remove("prova-1.0.0.zip");
    assert!(matches!(attempt(&index), CatalogError::NotFound));
    assert!(!dir.path().join("plugins").exists());
}

/// O README vem de fora do pacote: também só vale o que o índice diz.
#[test]
fn an_altered_readme_is_not_shown() {
    let (server, dir) = (Server::default(), tempfile::tempdir().unwrap());
    server.publish(4, "1.0.0", &[]);
    server.put("prova-1.0.0.md", b"# prova".to_vec());
    let catalog = refreshed(&server, dir.path()).unwrap();
    let result = server.source().readme(&catalog.plugins["prova"]);
    assert!(matches!(result, Err(CatalogError::Altered)));
}
