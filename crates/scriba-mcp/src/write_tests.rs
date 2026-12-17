use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use scriba_core::vault::VaultPath;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{Access, Host, Server, serve};

type Changes = Rc<RefCell<Vec<PathBuf>>>;

struct FakeHost {
    root: PathBuf,
    access: Access,
    changes: Changes,
}

impl Host for FakeHost {
    fn known_vaults(&self) -> Vec<PathBuf> {
        vec![self.root.clone()]
    }
    fn access(&self, _: &Path) -> Access {
        self.access
    }
    fn index_cache(&self, _: &Path) -> Option<PathBuf> {
        None
    }
    fn changed(&self, _: &Path, paths: &[PathBuf]) {
        self.changes.borrow_mut().extend(paths.iter().cloned());
    }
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

fn setup(access: Access) -> (TempDir, Server, Changes) {
    let dir = TempDir::new().unwrap();
    let changes = Changes::default();
    let host = FakeHost {
        root: dir.path().to_path_buf(),
        access,
        changes: changes.clone(),
    };
    (dir, Server::new(Box::new(host), None), changes)
}

/// Devolve `(isError, texto)`.
fn call(s: &mut Server, root: &Path, tool: &str, mut args: Value) -> (bool, String) {
    args["vault"] = json!(root.display().to_string());
    let msg = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":tool,"arguments":args}});
    let mut out = Vec::new();
    serve(msg.to_string().as_bytes(), &mut out, s).unwrap();
    let reply: Value = serde_json::from_slice(&out).unwrap();
    let result = &reply["result"];
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    (result["isError"].as_bool().unwrap(), text)
}

fn ok(s: &mut Server, root: &Path, tool: &str, args: Value) -> Value {
    let (is_error, text) = call(s, root, tool, args);
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

fn stamp_of(s: &mut Server, root: &Path, path: &str) -> String {
    let note = ok(s, root, "read_note", json!({"path": path}));
    note["stamp"].as_str().unwrap().to_string()
}

fn disk(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

#[test]
fn create_then_create_again_is_refused() {
    let (dir, mut s, changes) = setup(Access::Write);
    let root = dir.path();
    let made = ok(
        &mut s,
        root,
        "create_note",
        json!({"path": "n/a.md", "text": "hi\n"}),
    );
    assert_eq!(made["path"], "n/a.md");
    assert_eq!(disk(root, "n/a.md"), "hi\n");
    assert_eq!(made["stamp"], stamp_of(&mut s, root, "n/a.md"));
    let listed = ok(&mut s, root, "list_notes", json!({}));
    assert_eq!(listed["notes"], json!(["n/a.md"]));
    assert_eq!(changes.borrow().len(), 1);
    assert!(changes.borrow()[0].ends_with("a.md"));
    let (err, text) = call(
        &mut s,
        root,
        "create_note",
        json!({"path": "n/a.md", "text": "x"}),
    );
    assert!(err);
    assert_eq!(text, "mcp.error.exists");
    assert_eq!(disk(root, "n/a.md"), "hi\n");
}

#[test]
fn append_adds_a_break_only_when_missing() {
    let (dir, mut s, _) = setup(Access::Write);
    let root = dir.path();
    fs::write(root.join("a.md"), "one").unwrap();
    ok(
        &mut s,
        root,
        "append_to_note",
        json!({"path": "a.md", "text": "two\n"}),
    );
    assert_eq!(disk(root, "a.md"), "one\ntwo\n");
    ok(
        &mut s,
        root,
        "append_to_note",
        json!({"path": "a.md", "text": "three"}),
    );
    assert_eq!(disk(root, "a.md"), "one\ntwo\nthree");
}

#[test]
fn replace_needs_exactly_one_match() {
    let (dir, mut s, changes) = setup(Access::Write);
    let root = dir.path();
    fs::write(root.join("a.md"), "foo bar foo baz").unwrap();
    let stamp = stamp_of(&mut s, root, "a.md");
    let args = |old: &str| json!({"path": "a.md", "old": old, "new": "X", "stamp": stamp});
    let (err, text) = call(&mut s, root, "replace_in_note", args("nope"));
    assert!((err, text.as_str()) == (true, "mcp.error.match_none"));
    let (err, text) = call(&mut s, root, "replace_in_note", args("foo"));
    assert!((err, text.as_str()) == (true, "mcp.error.match_many"));
    assert_eq!(disk(root, "a.md"), "foo bar foo baz");
    assert!(changes.borrow().is_empty());
    let done = ok(&mut s, root, "replace_in_note", args("baz"));
    assert_eq!(disk(root, "a.md"), "foo bar foo X");
    assert_eq!(done["stamp"], stamp_of(&mut s, root, "a.md"));
    assert_eq!(changes.borrow().len(), 1);
}

#[test]
fn stale_stamp_is_refused_without_touching_the_disk() {
    let (dir, mut s, changes) = setup(Access::Write);
    let root = dir.path();
    fs::write(root.join("a.md"), "before").unwrap();
    let stamp = stamp_of(&mut s, root, "a.md");
    fs::write(root.join("a.md"), "changed outside").unwrap();
    let replace = json!({"path": "a.md", "old": "changed", "new": "X", "stamp": stamp});
    let property = json!({"path": "a.md", "key": "k", "value": "v", "stamp": stamp});
    for (tool, args) in [("replace_in_note", replace), ("set_property", property)] {
        let (err, text) = call(&mut s, root, tool, args);
        assert!((err, text.as_str()) == (true, "mcp.error.stale"), "{tool}");
    }
    assert_eq!(disk(root, "a.md"), "changed outside");
    assert!(changes.borrow().is_empty());
}

#[test]
fn set_property_creates_frontmatter_and_keeps_the_rest() {
    let (dir, mut s, _) = setup(Access::Write);
    let root = dir.path();
    fs::write(root.join("a.md"), "# Title\nbody\n").unwrap();
    let stamp = stamp_of(&mut s, root, "a.md");
    let set =
        |key: &str, stamp: &str| json!({"path": "a.md", "key": key, "value": "v", "stamp": stamp});
    let first = ok(&mut s, root, "set_property", set("status", &stamp));
    let text = disk(root, "a.md");
    assert!(
        text.starts_with("---\n") && text.contains("status: v"),
        "{text}"
    );
    assert!(text.ends_with("# Title\nbody\n"));
    let stamp = first["stamp"].as_str().unwrap();
    ok(&mut s, root, "set_property", set("other", stamp));
    let text = disk(root, "a.md");
    assert!(
        text.contains("status: v") && text.contains("other: v"),
        "{text}"
    );
}

#[test]
fn read_access_refuses_every_write_tool() {
    let (dir, mut s, changes) = setup(Access::Read);
    let root = dir.path();
    fs::write(root.join("a.md"), "x").unwrap();
    let calls = [
        ("create_note", json!({"path": "b.md", "text": "x"})),
        ("append_to_note", json!({"path": "a.md", "text": "y"})),
        (
            "replace_in_note",
            json!({"path": "a.md", "old": "x", "new": "y", "stamp": "1-1"}),
        ),
        (
            "set_property",
            json!({"path": "a.md", "key": "k", "value": "v", "stamp": "1-1"}),
        ),
    ];
    for (tool, args) in calls {
        let (err, text) = call(&mut s, root, tool, args);
        assert!(
            (err, text.as_str()) == (true, "mcp.error.read_only"),
            "{tool}"
        );
    }
    assert_eq!(disk(root, "a.md"), "x");
    assert!(!root.join("b.md").exists());
    assert!(changes.borrow().is_empty());
}
