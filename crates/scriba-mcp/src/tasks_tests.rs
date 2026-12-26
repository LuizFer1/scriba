use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jiff::{ToSpan, Zoned};
use scriba_core::vault::VaultPath;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{Access, Host, Server, serve};

type Opened = Rc<RefCell<Vec<(String, Option<u32>)>>>;

struct FakeHost {
    root: PathBuf,
    access: Access,
    opened: Opened,
    /// Os plugins desligados.
    off: &'static [&'static str],
}

impl Host for FakeHost {
    fn known_vaults(&self) -> Vec<PathBuf> {
        vec![self.root.clone()]
    }
    fn access(&self, _: &Path) -> Access {
        self.access
    }
    fn plugin_on(&self, id: &str) -> bool {
        !self.off.contains(&id)
    }
    fn index_cache(&self, _: &Path) -> Option<PathBuf> {
        None
    }
    fn changed(&self, _: &Path, _: &[PathBuf]) {}
    fn trash(&self, _: &Path) -> Result<(), String> {
        Err("no trash".into())
    }
    fn open(&self, _: &Path, note: &VaultPath, line: Option<u32>) -> Result<(), String> {
        self.opened.borrow_mut().push((note.to_string(), line));
        Ok(())
    }
    fn message(&self, key: &str, _: &[(&str, &str)]) -> String {
        key.to_string()
    }
}

fn setup(access: Access) -> (TempDir, Server, Opened) {
    let dir = TempDir::new().unwrap();
    let opened = Opened::default();
    let host = FakeHost {
        root: dir.path().to_path_buf(),
        access,
        opened: opened.clone(),
        off: &[],
    };
    (dir, Server::new(Box::new(host), None), opened)
}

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

fn day(offset: i64) -> String {
    Zoned::now()
        .date()
        .checked_add(offset.days())
        .unwrap()
        .to_string()
}

fn listed(s: &mut Server, root: &Path, args: Value) -> Vec<String> {
    let found = ok(s, root, "list_tasks", args);
    let tasks = found["tasks"].as_array().unwrap();
    tasks
        .iter()
        .map(|t| t["text"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn list_tasks_filters() {
    let (dir, mut s, _) = setup(Access::Read);
    let root = dir.path();
    let (yesterday, today) = (day(-1), day(0));
    fs::write(
        root.join("a.md"),
        format!(
            "- [ ] late \u{1F4C5} {yesterday}\n- [ ] now \u{1F4C5} {today}\n- [x] finished\n- [ ] someday\n"
        ),
    )
    .unwrap();
    fs::write(root.join("b.md"), "- [ ] other\n").unwrap();
    assert_eq!(
        listed(&mut s, root, json!({})),
        ["late", "now", "someday", "other"]
    );
    assert_eq!(listed(&mut s, root, json!({"filter": "overdue"})), ["late"]);
    assert_eq!(listed(&mut s, root, json!({"filter": "today"})), ["now"]);
    let in_note = ok(
        &mut s,
        root,
        "list_tasks",
        json!({"filter": "note", "path": "a.md"}),
    );
    assert_eq!(in_note["tasks"].as_array().unwrap().len(), 4);
    assert_eq!(in_note["tasks"][2]["status"], "done");
    assert_eq!(in_note["tasks"][2]["line"], 3);
    assert_eq!(in_note["tasks"][2]["note"], "a.md");
    assert!(call(&mut s, root, "list_tasks", json!({"filter": "x"})).0);
}

#[test]
fn add_task_without_note_creates_the_daily_from_the_template() {
    let (dir, mut s, _) = setup(Access::Write);
    let root = dir.path();
    fs::create_dir_all(root.join(".scriba")).unwrap();
    fs::write(
        root.join(".scriba/config.json"),
        r#"{"daily_template":"Templates/Daily"}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("Templates")).unwrap();
    fs::write(root.join("Templates/Daily.md"), "# {{title}}\n").unwrap();
    let added = ok(
        &mut s,
        root,
        "add_task",
        json!({"text": "buy milk", "due": "2030-01-02"}),
    );
    let daily = format!("{}.md", day(0));
    assert_eq!(added["path"], daily.as_str());
    let text = fs::read_to_string(root.join(&daily)).unwrap();
    assert_eq!(
        text,
        format!("# {}\n- [ ] buy milk [due:: 2030-01-02]\n", day(0))
    );
    let read = ok(&mut s, root, "daily_note", json!({}));
    assert_eq!(read["exists"], true);
    assert_eq!(read["created"], false);
}

#[test]
fn add_task_errors() {
    let (dir, mut s, _) = setup(Access::Write);
    let root = dir.path();
    let missing = call(
        &mut s,
        root,
        "add_task",
        json!({"text": "x", "note": "none.md"}),
    );
    assert_eq!(missing, (true, "mcp.error.not_found".into()));
    fs::write(root.join("a.md"), "").unwrap();
    let bad_due = call(
        &mut s,
        root,
        "add_task",
        json!({"text": "x", "note": "a.md", "due": "soon"}),
    );
    assert_eq!(bad_due, (true, "mcp.error.invalid_value".into()));
    assert_eq!(fs::read_to_string(root.join("a.md")).unwrap(), "");
}

#[test]
fn set_task_status_checks_the_expected_text() {
    let (dir, mut s, _) = setup(Access::Write);
    let root = dir.path();
    fs::write(root.join("a.md"), "intro\n- [ ] pay rent\n").unwrap();
    let args =
        |expected: &str| json!({"note": "a.md", "line": 2, "expected": expected, "status": "done"});
    let refused = call(&mut s, root, "set_task_status", args("other"));
    assert_eq!(refused, (true, "mcp.error.task_changed".into()));
    assert_eq!(
        fs::read_to_string(root.join("a.md")).unwrap(),
        "intro\n- [ ] pay rent\n"
    );
    ok(&mut s, root, "set_task_status", args("pay rent"));
    assert!(
        fs::read_to_string(root.join("a.md"))
            .unwrap()
            .contains("- [x] pay rent")
    );
}

#[test]
fn set_task_status_adds_the_recurrence_line() {
    let (dir, mut s, _) = setup(Access::Write);
    let root = dir.path();
    fs::write(
        root.join("a.md"),
        "- [ ] water \u{1F501} every day \u{1F4C5} 2030-01-01\n",
    )
    .unwrap();
    ok(
        &mut s,
        root,
        "set_task_status",
        json!({"note": "a.md", "line": 1, "expected": "water", "status": "done"}),
    );
    let text = fs::read_to_string(root.join("a.md")).unwrap();
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(text.contains("2030-01-02"));
}

#[test]
fn daily_note_with_read_access_creates_nothing() {
    let (dir, mut s, _) = setup(Access::Read);
    let root = dir.path();
    let read = ok(&mut s, root, "daily_note", json!({"date": "2030-05-06"}));
    assert_eq!(read["path"], "2030-05-06.md");
    assert_eq!(read["exists"], false);
    assert!(!root.join("2030-05-06.md").exists());
    assert!(call(&mut s, root, "add_task", json!({"text": "x"})).0);
}

#[test]
fn open_in_app_passes_note_and_line() {
    let (dir, mut s, opened) = setup(Access::Read);
    ok(
        &mut s,
        dir.path(),
        "open_in_app",
        json!({"path": "a.md", "line": 7}),
    );
    ok(&mut s, dir.path(), "open_in_app", json!({"path": "b.md"}));
    assert_eq!(
        *opened.borrow(),
        [("a.md".to_string(), Some(7)), ("b.md".to_string(), None)]
    );
}

#[test]
fn without_the_tasks_plugin_its_tools_leave_and_refuse() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("a.md"), "- [ ] pay rent\n").unwrap();
    let host = FakeHost {
        root: root.to_path_buf(),
        access: Access::Write,
        opened: Opened::default(),
        off: &["tasks"],
    };
    let mut s = Server::new(Box::new(host), None);
    let tools = tool_list(&mut s);
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(names.contains(&"daily_note"));
    for (tool, args) in [
        ("list_tasks", json!({})),
        ("add_task", json!({"text": "x"})),
        ("add_task", json!({"text": "x", "note": "a.md"})),
        (
            "set_task_status",
            json!({"note": "a.md", "line": 1, "expected": "pay rent", "status": "done"}),
        ),
    ] {
        assert!(!names.contains(&tool));
        let refused = call(&mut s, root, tool, args);
        assert_eq!(refused, (true, "mcp.error.tasks_off".into()));
    }
    assert_eq!(
        fs::read_to_string(root.join("a.md")).unwrap(),
        "- [ ] pay rent\n"
    );
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

fn tool_list(s: &mut Server) -> Vec<Value> {
    let mut out = Vec::new();
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    serve(list.as_bytes(), &mut out, s).unwrap();
    let reply: Value = serde_json::from_slice(&out).unwrap();
    reply["result"]["tools"].as_array().unwrap().clone()
}

#[test]
fn daily_off_takes_the_daily_note_and_asks_add_task_for_a_note() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("a.md"), "").unwrap();
    let host = FakeHost {
        root: root.to_path_buf(),
        access: Access::Write,
        opened: Opened::default(),
        off: &["daily"],
    };
    let mut s = Server::new(Box::new(host), None);

    let tools = tool_list(&mut s);
    assert!(tools.iter().all(|t| t["name"] != "daily_note"));
    let add = tools.iter().find(|t| t["name"] == "add_task").unwrap();
    assert_eq!(add["inputSchema"]["required"], json!(["text", "note"]));

    let refused = call(&mut s, root, "daily_note", json!({}));
    assert_eq!(refused, (true, "mcp.error.daily_off".into()));
    let refused = call(&mut s, root, "add_task", json!({"text": "x"}));
    assert_eq!(refused, (true, "mcp.error.note_required".into()));
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);

    ok(
        &mut s,
        root,
        "add_task",
        json!({"text": "x", "note": "a.md"}),
    );
    assert_eq!(fs::read_to_string(root.join("a.md")).unwrap(), "- [ ] x\n");
}
