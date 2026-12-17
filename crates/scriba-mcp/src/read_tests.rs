use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use scriba_core::index::first_read;
use scriba_core::vault::VaultPath;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{Access, Host, Server, serve};

struct VaultHost {
    root: PathBuf,
    cache: Option<PathBuf>,
}

impl Host for VaultHost {
    fn known_vaults(&self) -> Vec<PathBuf> {
        vec![self.root.clone()]
    }
    fn access(&self, _: &Path) -> Access {
        Access::Read
    }
    fn index_cache(&self, _: &Path) -> Option<PathBuf> {
        self.cache.clone()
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

fn write(root: &Path, rel: &str, text: &str) {
    let file = root.join(rel);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn sample_vault() -> TempDir {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write(
        root,
        "a.md",
        "---\ntitle: Alpha\ntags: [x, y]\n---\nSee [[b]] and [[ghost]] #topic\n",
    );
    write(root, "docs/b.md", "Banana body #topic/sub\n");
    write(root, "secret/c.md", "Banana secret [[a]]\n");
    write(
        root,
        ".scriba/config.json",
        r#"{"excluded_folders":["secret"]}"#,
    );
    dir
}

fn server(root: &Path, cache: Option<PathBuf>) -> Server {
    let host = VaultHost {
        root: root.to_path_buf(),
        cache,
    };
    Server::new(Box::new(host), None)
}

fn call(s: &mut Server, tool: &str, args: Value) -> Value {
    let msg = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":tool,"arguments":args}});
    let mut out = Vec::new();
    serve(msg.to_string().as_bytes(), &mut out, s).unwrap();
    let reply: Value = serde_json::from_slice(&out).unwrap();
    let result = &reply["result"];
    assert_eq!(result["isError"], false, "{reply}");
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}

fn vault(root: &Path) -> Value {
    json!({ "vault": root.display().to_string() })
}

fn with(root: &Path, extra: Value) -> Value {
    let mut args = vault(root);
    args.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    args
}

#[test]
fn list_notes_skips_excluded_folders_and_filters_by_folder() {
    let dir = sample_vault();
    let mut s = server(dir.path(), None);
    let all = call(&mut s, "list_notes", vault(dir.path()));
    assert_eq!(all["notes"], json!(["a.md", "docs/b.md"]));
    let docs = call(
        &mut s,
        "list_notes",
        with(dir.path(), json!({"folder": "docs"})),
    );
    assert_eq!(docs["notes"], json!(["docs/b.md"]));
}

#[test]
fn read_note_returns_text_properties_and_stamp() {
    let dir = sample_vault();
    let mut s = server(dir.path(), None);
    let note = call(
        &mut s,
        "read_note",
        with(dir.path(), json!({"path": "a.md"})),
    );
    assert_eq!(note["path"], "a.md");
    assert!(note["text"].as_str().unwrap().contains("See [[b]]"));
    assert_eq!(note["properties"]["title"], "Alpha");
    assert_eq!(note["properties"]["tags"], json!(["x", "y"]));
    assert!(!note["stamp"].as_str().unwrap().is_empty());
}

#[test]
fn search_hides_excluded_folders_and_respects_the_limit() {
    let dir = sample_vault();
    let mut s = server(dir.path(), None);
    let found = call(
        &mut s,
        "search",
        with(dir.path(), json!({"query": "banana"})),
    );
    let paths: Vec<_> = found["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["path"].clone())
        .collect();
    assert_eq!(paths, [json!("docs/b.md")]);
    let none = call(
        &mut s,
        "search",
        with(dir.path(), json!({"query": "e", "limit": 1})),
    );
    assert!(none["results"].as_array().unwrap().len() <= 1);
}

#[test]
fn links_and_tags() {
    let dir = sample_vault();
    let mut s = server(dir.path(), None);
    let back = call(
        &mut s,
        "backlinks",
        with(dir.path(), json!({"path": "docs/b.md"})),
    );
    assert_eq!(back["backlinks"][0]["source"], "a.md");
    let out = call(
        &mut s,
        "outgoing_links",
        with(dir.path(), json!({"path": "a.md"})),
    );
    assert_eq!(out["links"][0]["resolved"], "docs/b.md");
    assert_eq!(out["links"][1]["resolved"], Value::Null);
    let tags = call(&mut s, "list_tags", vault(dir.path()));
    let names: Vec<_> = tags["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].clone())
        .collect();
    assert!(names.contains(&json!("topic")) && names.contains(&json!("topic/sub")));
}

#[test]
fn a_note_created_after_the_first_call_shows_up_in_the_next() {
    let dir = sample_vault();
    let mut s = server(dir.path(), None);
    call(&mut s, "list_notes", vault(dir.path()));
    write(dir.path(), "new.md", "fresh\n");
    let notes = call(&mut s, "list_notes", vault(dir.path()));
    assert!(
        notes["notes"]
            .as_array()
            .unwrap()
            .contains(&json!("new.md"))
    );
}

#[test]
fn the_server_reads_the_cache_without_touching_it() {
    let dir = sample_vault();
    let cache_dir = TempDir::new().unwrap();
    let cache = cache_dir.path().join("index.db");
    let (_, writer) = first_read(dir.path(), Some(cache.clone()), false);
    writer.unwrap().finish();
    let stat = || {
        let meta = fs::metadata(&cache).unwrap();
        (fs::read(&cache).unwrap(), meta.modified().unwrap())
    };
    let before = stat();
    let mut s = server(dir.path(), Some(cache.clone()));
    let found = call(
        &mut s,
        "search",
        with(dir.path(), json!({"query": "banana"})),
    );
    assert_eq!(found["results"].as_array().unwrap().len(), 1);
    write(dir.path(), "late.md", "banana late\n");
    let found = call(
        &mut s,
        "search",
        with(dir.path(), json!({"query": "banana"})),
    );
    assert_eq!(found["results"].as_array().unwrap().len(), 2);
    assert!(stat() == before, "cache file changed");
}

/// Meta G8: menos de 2 s do initialize à primeira busca, com cache. Rodar à mão:
/// `cargo test -p scriba-mcp --release -- --ignored five_thousand`.
#[test]
#[ignore]
fn five_thousand_notes_answer_the_first_search_fast() {
    let dir = TempDir::new().unwrap();
    for i in 0..5000 {
        write(
            dir.path(),
            &format!("d{}/n{i}.md", i % 50),
            &format!("Note {i} about banana [[n{}]]\n", i + 1),
        );
    }
    let cache = dir.path().join("../scriba-g8-cache.db");
    let (_, writer) = first_read(dir.path(), Some(cache.clone()), false);
    writer.unwrap().finish();
    let started = Instant::now();
    let mut s = server(dir.path(), Some(cache.clone()));
    let init = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}});
    serve(init.to_string().as_bytes(), &mut Vec::new(), &mut s).unwrap();
    call(
        &mut s,
        "search",
        with(dir.path(), json!({"query": "banana"})),
    );
    let elapsed = started.elapsed();
    let _ = fs::remove_file(&cache);
    assert!(elapsed.as_secs_f64() < 2.0, "{elapsed:?}");
}
