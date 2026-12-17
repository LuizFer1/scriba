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
    bin: PathBuf,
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
    fn trash(&self, path: &Path) -> Result<(), String> {
        let name = path.file_name().unwrap_or_default();
        fs::rename(path, self.bin.join(name)).map_err(|e| e.to_string())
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
    let bin = TempDir::new().unwrap().keep();
    let changes = Changes::default();
    let host = FakeHost {
        root: dir.path().to_path_buf(),
        access,
        changes: changes.clone(),
        bin,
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

fn write(root: &Path, rel: &str, text: &str) {
    let file = root.join(rel);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

#[test]
fn rename_and_move_rewrite_links_and_report_counts() {
    let (dir, mut s, changes) = setup(Access::Write);
    let root = dir.path();
    write(root, "a.md", "x");
    write(root, "b.md", "see [[a]] and [[a]]\n");
    let renamed = ok(
        &mut s,
        root,
        "rename_note",
        json!({"path": "a.md", "new_name": "c.md"}),
    );
    assert_eq!(
        renamed,
        json!({"moved": "c.md", "links": 2, "notes": 1, "failed": []})
    );
    assert!(!root.join("a.md").exists() && root.join("c.md").exists());
    assert_eq!(disk(root, "b.md"), "see [[c]] and [[c]]\n");
    assert_eq!(changes.borrow().len(), 3);
    let moved = ok(
        &mut s,
        root,
        "move_note",
        json!({"path": "c.md", "to": "pasta/c.md"}),
    );
    assert_eq!(moved["moved"], "pasta/c.md");
    assert_eq!(moved["notes"], 0);
    assert!(root.join("pasta/c.md").exists());
}

#[test]
fn existing_destination_is_refused() {
    let (dir, mut s, changes) = setup(Access::Write);
    let root = dir.path();
    write(root, "a.md", "a");
    write(root, "b.md", "b");
    let (err, text) = call(
        &mut s,
        root,
        "rename_note",
        json!({"path": "a.md", "new_name": "b.md"}),
    );
    assert!((err, text.as_str()) == (true, "mcp.error.exists"));
    let (err, _) = call(
        &mut s,
        root,
        "move_note",
        json!({"path": "a.md", "to": "b.md"}),
    );
    assert!(err);
    assert_eq!(
        (disk(root, "a.md"), disk(root, "b.md")),
        ("a".into(), "b".into())
    );
    assert!(changes.borrow().is_empty());
}

#[test]
fn delete_sends_notes_and_empty_folders_to_the_trash() {
    let (dir, mut s, changes) = setup(Access::Write);
    let root = dir.path();
    write(root, "a.md", "a");
    fs::create_dir(root.join("vazia")).unwrap();
    ok(&mut s, root, "delete_note", json!({"path": "a.md"}));
    ok(&mut s, root, "delete_note", json!({"path": "vazia"}));
    assert!(!root.join("a.md").exists() && !root.join("vazia").exists());
    assert_eq!(changes.borrow().len(), 2);
}

#[test]
fn folder_with_content_is_refused() {
    let (dir, mut s, changes) = setup(Access::Write);
    let root = dir.path();
    write(root, "pasta/a.md", "a");
    let (err, text) = call(&mut s, root, "delete_note", json!({"path": "pasta"}));
    assert!((err, text.as_str()) == (true, "mcp.error.folder_not_empty"));
    assert!(root.join("pasta/a.md").exists());
    assert!(changes.borrow().is_empty());
}

#[test]
fn read_access_refuses_organizing() {
    let (dir, mut s, changes) = setup(Access::Read);
    let root = dir.path();
    write(root, "a.md", "a");
    let calls = [
        ("rename_note", json!({"path": "a.md", "new_name": "b.md"})),
        ("move_note", json!({"path": "a.md", "to": "b.md"})),
        ("delete_note", json!({"path": "a.md"})),
    ];
    for (tool, args) in calls {
        let (err, text) = call(&mut s, root, tool, args);
        assert!(
            (err, text.as_str()) == (true, "mcp.error.read_only"),
            "{tool}"
        );
    }
    assert!(root.join("a.md").exists() && changes.borrow().is_empty());
}

#[test]
fn access_off_is_reported_before_an_invalid_path_or_status() {
    let (dir, mut s, _) = setup(Access::Off);
    let root = dir.path();
    let calls = [
        (
            "rename_note",
            json!({"path": "../x.md", "new_name": "b.md"}),
        ),
        ("move_note", json!({"path": ".a/x.md", "to": "b.md"})),
        ("delete_note", json!({"path": "../x.md"})),
        (
            "set_task_status",
            json!({"note": "a.md", "line": 1, "status": "?"}),
        ),
    ];
    for (tool, args) in calls {
        let (err, text) = call(&mut s, root, tool, args);
        assert!(
            (err, text.as_str()) == (true, "mcp.error.access_off"),
            "{tool}: {text}"
        );
    }
}

#[test]
fn hidden_destinations_are_refused() {
    let (dir, mut s, _) = setup(Access::Write);
    let root = dir.path();
    write(root, "a.md", "a");
    let (err, text) = call(
        &mut s,
        root,
        "move_note",
        json!({"path": "a.md", "to": ".scriba/a.md"}),
    );
    assert!((err, text.as_str()) == (true, "mcp.error.path_invalid"));
    let (err, _) = call(
        &mut s,
        root,
        "rename_note",
        json!({"path": "a.md", "new_name": ".b.md"}),
    );
    assert!(err);
    let (err, _) = call(&mut s, root, "delete_note", json!({"path": ".scriba"}));
    assert!(err);
    assert!(root.join("a.md").exists());
}

fn disk(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

#[test]
fn only_notes_move_as_files_and_folders_keep_working() {
    let (dir, mut s, changes) = setup(Access::Write);
    let root = dir.path();
    write(root, "a.md", "a");
    write(root, "img.png", "p");
    write(root, "pasta/n.md", "n");
    let refused = [
        ("rename_note", json!({"path": "a.md", "new_name": "a.bat"})),
        ("move_note", json!({"path": "img.png", "to": "img2.png"})),
        ("move_note", json!({"path": "pasta", "to": "pasta.md"})),
    ];
    for (tool, args) in refused {
        let (err, text) = call(&mut s, root, tool, args);
        assert!((err, text.as_str()) == (true, "mcp.error.not_note"));
    }
    assert!(root.join("a.md").exists() && root.join("img.png").exists());
    assert!(changes.borrow().is_empty());
    let moved = ok(
        &mut s,
        root,
        "move_note",
        json!({"path": "pasta", "to": "outra"}),
    );
    assert_eq!(moved["moved"], "outra");
    assert!(root.join("outra/n.md").exists());
}
