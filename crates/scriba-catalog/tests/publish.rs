//! Do repositório do catálogo ao índice que o Scriba aceita, sem rede: o que
//! sai da ferramenta é lido pela mesma rotina do aplicativo.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use jiff::{Timestamp, ToSpan};
use scriba_catalog::{Draft, Listings, sign};
use scriba_community::{Catalog, CatalogError, Source, Surroundings};
use scriba_core::update::sign::SecretKey;
use scriba_core::update::{Fetch, Response, Version};
use serde_json::{Value, json};

const AROUND: Surroundings = Surroundings {
    block_taken: |_| false,
    keys_valid: |_| true,
};
const URL: &str = "https://catalogo.exemplo";
const FIRST: &str = "1111111111111111111111111111111111111111";
const SECOND: &str = "2222222222222222222222222222222222222222";

/// Só o bastante para o motor aceitar; a resposta é `{}`.
const EMPTY: &str = r#"(module
    (memory (export "memory") 1)
    (data (i32.const 65000) "{}")
    (func (export "scriba_alloc") (param i32) (result i32) i32.const 0)
    (func (export "scriba_call") (param i32 i32) (result i64) i64.const 0xfde800000002))"#;

/// Os arquivos publicados, numa pasta.
struct Published(PathBuf);

impl Fetch for &Published {
    fn ask(&self, _: &str) -> io::Result<Response> {
        unreachable!()
    }

    fn get(&self, url: &str, _: u64, out: &mut dyn Write) -> io::Result<Response> {
        let name = url.strip_prefix(URL).unwrap().trim_start_matches('/');
        let content = std::fs::read(self.0.join(name));
        let status = if content.is_ok() { 200 } else { 404 };
        out.write_all(&content.unwrap_or_default())?;
        Ok(Response {
            status,
            ..Response::default()
        })
    }
}

/// O repositório do catálogo, o que foi compilado e o que está publicado.
struct Repository {
    root: tempfile::TempDir,
}

fn key() -> SecretKey {
    SecretKey::from_seed([9; 32])
}

fn now() -> Timestamp {
    "2027-01-10T12:00:00Z".parse().unwrap()
}

fn github(id: &str) -> String {
    format!("https://github.com/fulano/{id}")
}

impl Repository {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for folder in ["repo/plugins", "built", "published"] {
            std::fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        let repository = Self { root };
        repository.block(json!([]));
        repository
    }

    fn at(&self, path: &str) -> PathBuf {
        self.root.path().join(path)
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        std::fs::write(self.at(path), content).unwrap();
    }

    fn list(&self, id: &str, commit: &str) {
        let listing = json!({ "repository": github(id), "commit": commit });
        self.write(&format!("repo/plugins/{id}.json"), listing.to_string());
    }

    fn block(&self, blocked: Value) {
        self.write("repo/blocked.json", blocked.to_string());
    }

    /// O que o trabalho de compilar entregaria.
    fn build(&self, id: &str, version: &str, permissions: &[&str]) {
        let manifest = json!({
            "id": id, "version": version, "api": "1.0",
            "name": { "en": "Proof" }, "summary": { "en": "Proof" },
            "author": "fulano", "license": "MIT", "repository": github(id),
            "permissions": permissions, "um-campo-novo": true,
        });
        self.write("built/manifest.json", manifest.to_string());
        self.write("built/plugin.wasm", wat::parse_str(EMPTY).unwrap());
        self.write("built/README.md", format!("# {id} {version}"));
    }

    fn listings(&self) -> Listings {
        Listings::read(&self.at("repo")).unwrap()
    }

    fn published(&self) -> Draft {
        let index = std::fs::read(self.at("published/index.signed")).ok();
        index.map_or_else(Draft::default, |index| {
            Draft::published(&index, &key().public()).unwrap()
        })
    }

    /// Publica o que está em `built`, ou só assina de novo.
    fn publish(&self, built: Option<&str>, now: Timestamp) -> Result<Catalog, String> {
        let folder = self.at("built");
        let built = built.map(|id| (id, folder.as_path()));
        let out = self.at("published");
        let draft = self.published().update(&self.listings(), built, &out)?;
        std::fs::write(out.join("index.signed"), sign(&draft, &key(), now)?).unwrap();
        self.seen(self.root.path()).map_err(|e| format!("{e:?}"))
    }

    /// O que o Scriba vê.
    fn seen(&self, dir: &Path) -> Result<Catalog, CatalogError> {
        let published = Published(self.at("published"));
        source(&published).refresh(dir)
    }

    fn next(&self) -> Option<(String, bool)> {
        let next = self.published().next(&self.listings())?;
        Some((next.id, next.more))
    }
}

fn source(published: &Published) -> Source<&Published> {
    Source {
        url: URL.to_owned(),
        key: key().public(),
        fetch: published,
        around: AROUND,
    }
}

#[test]
fn a_built_plugin_installs_from_the_index() {
    let repository = Repository::new();
    repository.list("prova", FIRST);
    repository.build("prova", "1.0.0", &["notes:read"]);
    let catalog = repository.publish(Some("prova"), now()).unwrap();
    let published = Published(repository.at("published"));
    let source = source(&published);
    let ready = source.download(&catalog, "prova", now()).unwrap();
    assert_eq!(ready.package.manifest.version, Version::new(1, 0, 0));
    let entry = &catalog.plugins["prova"];
    assert_eq!(source.readme(entry).unwrap(), "# prova 1.0.0");
    // Vale por 30 dias: a assinatura de toda semana pode falhar três vezes.
    assert!(catalog.is_fresh(now() + (24 * 29).hours()));
    assert!(!catalog.is_fresh(now() + (24 * 30).hours()));
}

#[test]
fn only_what_changed_is_built() {
    let repository = Repository::new();
    assert_eq!(repository.next(), None);
    repository.list("prova", FIRST);
    repository.list("outra", FIRST);
    // Um por vez: um plugin compilado não alcança o arquivo de outro.
    assert_eq!(repository.next(), Some(("outra".into(), true)));
    repository.build("outra", "1.0.0", &[]);
    repository.publish(Some("outra"), now()).unwrap();
    assert_eq!(repository.next(), Some(("prova".into(), false)));
    repository.build("prova", "1.0.0", &[]);
    let catalog = repository.publish(Some("prova"), now()).unwrap();
    assert_eq!(catalog.plugins.len(), 2);
    assert_eq!(repository.next(), None);
    repository.list("prova", SECOND);
    assert_eq!(repository.next(), Some(("prova".into(), false)));
}

#[test]
fn who_reviews_sees_what_changed_since_the_last_time() {
    let repository = Repository::new();
    repository.list("prova", FIRST);
    let next = repository.published().next(&repository.listings()).unwrap();
    let tree = format!("{}/tree/{FIRST}", github("prova"));
    assert_eq!((next.review, next.permissions), (tree, None));
    repository.build("prova", "1.0.0", &["notes:read"]);
    repository.publish(Some("prova"), now()).unwrap();
    repository.list("prova", SECOND);
    let next = repository.published().next(&repository.listings()).unwrap();
    let compare = format!("{}/compare/{FIRST}...{SECOND}", github("prova"));
    let permissions = Some("notes:read".to_owned());
    assert_eq!((next.review, next.permissions), (compare, permissions));
}

#[test]
fn signing_again_keeps_the_plugins_and_moves_on() {
    let repository = Repository::new();
    repository.list("prova", FIRST);
    repository.build("prova", "1.0.0", &[]);
    let first = repository.publish(Some("prova"), now()).unwrap();
    // Um plugin à espera de compilar não impede a assinatura da semana.
    repository.list("nova", FIRST);
    let later = now() + (24 * 7).hours();
    let again = repository.publish(None, later).unwrap();
    assert_eq!(again.plugins, first.plugins);
    assert!(again.is_fresh(later + (24 * 29).hours()));
    assert!(again.number > first.number);
    // Mesmo com o relógio atrasado, o número não volta.
    let late = repository.publish(None, now()).unwrap();
    assert!(late.number > again.number);
}

#[test]
fn a_block_and_a_removal_reach_the_index() {
    let repository = Repository::new();
    repository.list("prova", FIRST);
    repository.build("prova", "1.0.0", &[]);
    repository.publish(Some("prova"), now()).unwrap();
    repository.block(json!([{ "id": "prova", "versions": ["1.0.0"], "why": { "en": "Bad" } }]));
    let catalog = repository.publish(None, now()).unwrap();
    let why = catalog.blocked("prova", &Version::new(1, 0, 0)).unwrap();
    assert_eq!(why.get("pt-BR"), "Bad");
    // Tirar da lista não solta o bloqueio.
    std::fs::remove_file(repository.at("repo/plugins/prova.json")).unwrap();
    let catalog = repository.publish(None, now()).unwrap();
    assert!(catalog.plugins.is_empty());
    assert!(catalog.blocked("prova", &Version::new(1, 0, 0)).is_some());
}

#[test]
fn a_package_that_is_not_the_listed_one_is_refused() {
    let repository = Repository::new();
    repository.list("prova", FIRST);
    let refused = |why: &str| {
        let error = repository.publish(Some("prova"), now()).unwrap_err();
        assert!(error.contains(why), "{error}");
        assert!(!repository.at("published/index.signed").exists());
    };
    // A compilação trocou o próprio manifesto pelo de outro plugin da lista:
    // seria instalado, sozinho, em quem já tem o outro.
    repository.list("outra", FIRST);
    repository.build("outra", "9.0.0", &[]);
    refused("outra");
    // O manifesto diz outro repositório: quem instala leria outro código.
    repository.build("prova", "1.0.0", &[]);
    let manifest = std::fs::read_to_string(repository.at("built/manifest.json")).unwrap();
    let manifest = manifest.replace("fulano/prova", "beltrano/prova");
    repository.write("built/manifest.json", manifest);
    refused("beltrano");
    // Escrito para um Scriba que ainda não existe.
    repository.build("prova", "1.0.0", &[]);
    let manifest = std::fs::read_to_string(repository.at("built/manifest.json")).unwrap();
    repository.write(
        "built/manifest.json",
        manifest.replace("\"1.0\"", "\"1.9\""),
    );
    refused("1.9");
}

/// Os arquivos de uma versão publicada não mudam: quem já a tem não saberia.
#[test]
fn new_code_needs_a_new_version() {
    let repository = Repository::new();
    repository.list("prova", FIRST);
    repository.build("prova", "1.1.0", &[]);
    repository.publish(Some("prova"), now()).unwrap();
    repository.list("prova", SECOND);
    for old in ["1.1.0", "1.0.9"] {
        repository.build("prova", old, &[]);
        let error = repository.publish(Some("prova"), now()).unwrap_err();
        assert!(error.contains(old), "{error}");
    }
    repository.build("prova", "1.1.1", &[]);
    repository.publish(Some("prova"), now()).unwrap();
}

#[test]
fn a_listing_says_only_where_the_code_is() {
    let repository = Repository::new();
    let good = json!({ "repository": github("prova"), "commit": FIRST, "folder": "a/b-c" });
    let read = |name: &str, listing: &Value| {
        repository.write(&format!("repo/plugins/{name}"), listing.to_string());
        let read = Listings::read(&repository.at("repo"));
        std::fs::remove_file(repository.at(&format!("repo/plugins/{name}"))).unwrap();
        read
    };
    assert!(read("prova.json", &good).is_ok());
    // Um nome que não é um id não vira caminho nem comando.
    for name in ["Prova.json", "a b.json", "$(x).json", "prova.txt"] {
        assert!(read(name, &good).is_err(), "{name}");
    }
    for (field, value) in [
        ("repository", json!("https://gitlab.com/fulano/prova")),
        ("repository", json!("https://github.com/fulano")),
        (
            "repository",
            json!("https://github.com/fulano/prova/tree/main"),
        ),
        ("repository", json!("https://github.com/fulano/$(x)")),
        ("repository", json!("https://github.com/fulano/..")),
        ("commit", json!("main")),
        ("commit", json!("1111111")),
        ("folder", json!("../fora")),
        ("folder", json!("/etc")),
        ("folder", json!("a b")),
        ("folder", json!("a\nid=x")),
        ("comit", json!(FIRST)),
    ] {
        let mut bad = good.clone();
        bad[field] = value.clone();
        assert!(read("prova.json", &bad).is_err(), "{field}: {value}");
    }
}

/// Um índice de outra chave não serve de ponto de partida.
#[test]
fn the_published_index_is_checked_first() {
    let repository = Repository::new();
    repository.publish(None, now()).unwrap();
    let index = std::fs::read(repository.at("published/index.signed")).unwrap();
    let other = SecretKey::from_seed([1; 32]).public();
    assert!(Draft::published(&index, &other).is_err());
}

/// Quem revisa descobre no pull request, e não com a lista já na `main`.
#[test]
fn a_block_that_the_app_would_not_read_is_refused_early() {
    let repository = Repository::new();
    // A pasta vazia só existe no Git com um arquivo destes.
    repository.write("repo/plugins/.gitkeep", "");
    assert!(Listings::read(&repository.at("repo")).is_ok());
    for bad in [
        json!([{ "versions": ["1.0.0"], "why": { "en": "Bad" } }]),
        json!([{ "id": "prova", "versions": ["1.0"] }]),
        json!([{ "id": "prova", "version": "1.0.0" }]),
        json!({ "id": "prova" }),
    ] {
        repository.block(bad.clone());
        assert!(Listings::read(&repository.at("repo")).is_err(), "{bad}");
    }
}
