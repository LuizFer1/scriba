//! Tarefas e nota diária: `list_tasks`, `add_task`, `set_task_status` e
//! `daily_note`. A lógica mora em `scriba_features::tasks` e `time::daily`.

use jiff::Zoned;
use jiff::civil::{Date, DateTime};
use serde_json::{Value, json};

use scriba_core::vault::{Vault, VaultConfig, VaultPath};
use scriba_features::tasks::{
    self, Filter, LineEdit, Query, Status, Task, append_task, apply_edits, parse_note,
};
use scriba_features::time::{DailyPlan, daily_note as plan_daily};

use crate::{Access, Server};

use super::read::{excluded, text_arg, tool};
use super::write::{failure, finish, modify};
use super::{error_result, ok_result};

type Handler = fn(&mut Server, &Value) -> Result<Value, String>;

pub fn definitions(daily_on: bool) -> Vec<Value> {
    let note = json!({ "type": "string", "description": "Note path relative to the vault." });
    // Sem Diárias não há nota padrão: `note` passa a ser obrigatório.
    let (add, add_required): (_, &[&str]) = if daily_on {
        (
            "Add a task to a note (default: today's daily note, created from its template).",
            &["text"],
        )
    } else {
        ("Add a task to a note.", &["text", "note"])
    };
    vec![
        tool(
            "list_tasks",
            "List tasks. filter: open (default), overdue, today or note (then give path).",
            json!({ "filter": { "type": "string" }, "path": note }),
            &[],
        ),
        tool(
            "add_task",
            add,
            json!({
                "text": { "type": "string" },
                "note": note,
                "due": { "type": "string", "description": "YYYY-MM-DD." },
            }),
            add_required,
        ),
        tool(
            "set_task_status",
            "Set a task's status (todo, done, cancelled, in_progress). Refused if the line no longer has the expected text.",
            json!({
                "note": note,
                "line": { "type": "integer", "description": "1-based line of the task." },
                "expected": { "type": "string", "description": "Task text as read from list_tasks." },
                "status": { "type": "string" },
            }),
            &["note", "line", "expected", "status"],
        ),
        tool(
            "daily_note",
            "Path and text of a daily note (default today). Created from its template when missing and writing is allowed.",
            json!({ "date": { "type": "string", "description": "YYYY-MM-DD." } }),
            &[],
        ),
    ]
}

/// O plugin de que a ferramenta precisa e o erro de quando ele está desligado.
pub fn plugin_of(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "list_tasks" | "add_task" | "set_task_status" => Some(("tasks", "mcp.error.tasks_off")),
        "daily_note" => Some(("daily", "mcp.error.daily_off")),
        _ => None,
    }
}

/// `None` quando `name` não é uma ferramenta de tarefas.
pub fn call(server: &mut Server, name: &str, args: &Value) -> Option<Value> {
    let run: Handler = match name {
        "list_tasks" => list_tasks,
        "add_task" => add_task,
        "set_task_status" => set_task_status,
        "daily_note" => daily_note,
        _ => return None,
    };
    // Antes de rodar: `add_task` sem nota já criaria a diária.
    if let Some((plugin, off)) = plugin_of(name)
        && !server.host.plugin_on(plugin)
    {
        return Some(error_result(&server.host.message(off, &[])));
    }
    Some(match run(server, args) {
        Ok(value) => ok_result(&value.to_string()),
        Err(text) => error_result(&text),
    })
}

fn invalid(server: &Server, what: &str) -> String {
    server
        .host
        .message("mcp.error.invalid_value", &[("value", what)])
}

fn date_arg(server: &Server, args: &Value, key: &str) -> Result<Option<Date>, String> {
    match text_arg(args, key) {
        "" => Ok(None),
        raw => raw.parse().map(Some).map_err(|_| invalid(server, raw)),
    }
}

fn status_name(status: Status) -> String {
    match status {
        Status::Todo => "todo".into(),
        Status::Done => "done".into(),
        Status::Cancelled => "cancelled".into(),
        Status::InProgress => "in_progress".into(),
        Status::Custom(c) => c.to_string(),
    }
}

fn parse_status(name: &str) -> Option<Status> {
    match name {
        "todo" => Some(Status::Todo),
        "done" => Some(Status::Done),
        "cancelled" => Some(Status::Cancelled),
        "in_progress" => Some(Status::InProgress),
        _ => None,
    }
}

/// As tarefas de `paths`, lendo cada nota do disco.
fn read_tasks(root: &std::path::Path, paths: &[VaultPath]) -> Vec<Task> {
    let Ok(vault) = Vault::open(root) else {
        return Vec::new();
    };
    paths
        .iter()
        .filter_map(|path| {
            let note = vault.read(path).ok()?;
            Some(parse_note(
                std::path::Path::new(path.as_str()),
                &note.content,
            ))
        })
        .flatten()
        .collect()
}

fn list_tasks(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, false)?;
    let (filter, only_open) = match text_arg(args, "filter") {
        "" | "open" => (Filter::All, true),
        "overdue" => (Filter::Overdue, false),
        "today" => (Filter::Today, false),
        "note" => (Filter::All, false),
        other => return Err(invalid(server, other)),
    };
    let paths: Vec<VaultPath> = if text_arg(args, "filter") == "note" {
        vec![server.note_path(text_arg(args, "path"))?]
    } else {
        let hidden = excluded(&root);
        let index = server.index(&root);
        index
            .files()
            .filter(|file| file.is_note() && !hidden.contains(file))
            .cloned()
            .collect()
    };
    let all = read_tasks(&root, &paths);
    let query = Query {
        filter,
        ..Query::default()
    };
    let found = tasks::select(&all, &query, today().date());
    let list: Vec<Value> = found
        .iter()
        .filter(|t| !only_open || t.status.is_open())
        .map(|t| {
            let note = t.path.to_string_lossy().replace('\\', "/");
            json!({ "note": note, "line": t.line, "text": t.description, "status": status_name(t.status) })
        })
        .collect();
    Ok(json!({ "tasks": list }))
}

fn today() -> DateTime {
    Zoned::now().datetime()
}

/// Caminho e conteúdo inicial da diária de `date` (hoje, sem data).
fn daily_plan(
    server: &Server,
    root: &std::path::Path,
    date: Option<Date>,
) -> Result<DailyPlan, String> {
    let when = date.map_or_else(today, |d| d.at(0, 0, 0, 0));
    let config = VaultConfig::read(root);
    let vault = Vault::open(root).map_err(|_| invalid(server, "vault"))?;
    plan_daily(&config, when, |p| vault.read(p).ok().map(|n| n.content)).map_err(|_| {
        server
            .host
            .message("mcp.error.path_invalid", &[("path", &config.daily_format)])
    })
}

/// Cria a diária pelo modelo se ainda não existe; `true` quando criou.
fn ensure_daily(
    server: &mut Server,
    root: &std::path::Path,
    plan: &DailyPlan,
) -> Result<bool, String> {
    let vault = Vault::open(root).map_err(|e| failure(server, &e, &plan.path))?;
    if vault.read(&plan.path).is_ok() {
        return Ok(false);
    }
    let (path, stamp) = vault
        .create_note(&plan.path, &plan.content)
        .map_err(|e| failure(server, &e, &plan.path))?;
    finish(server, root, &path, stamp)?;
    Ok(true)
}

fn daily_note(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, false)?;
    let date = date_arg(server, args, "date")?;
    let plan = daily_plan(server, &root, date)?;
    let can_write = server.host.access(&root) == Access::Write;
    let created = can_write && ensure_daily(server, &root, &plan)?;
    let text = Vault::open(&root)
        .and_then(|vault| vault.read(&plan.path))
        .ok()
        .map(|note| note.content);
    Ok(json!({
        "path": plan.path.as_str(),
        "exists": text.is_some(),
        "created": created,
        "text": text,
    }))
}

fn add_task(server: &mut Server, args: &Value) -> Result<Value, String> {
    let root = server.resolve(args, true)?;
    let due = date_arg(server, args, "due")?;
    let note = match text_arg(args, "note") {
        "" if !server.host.plugin_on("daily") => {
            return Err(server.host.message("mcp.error.note_required", &[]));
        }
        "" => {
            let plan = daily_plan(server, &root, None)?;
            ensure_daily(server, &root, &plan)?;
            plan.path.as_str().to_owned()
        }
        raw => raw.to_owned(),
    };
    let target = json!({ "vault": args["vault"], "path": note });
    modify(server, &target, false, |server, content| {
        append_task(content, text_arg(args, "text"), due)
            .map_err(|_| invalid(server, text_arg(args, "text")))
    })
}

fn set_task_status(server: &mut Server, args: &Value) -> Result<Value, String> {
    server.resolve(args, true)?;
    let status = parse_status(text_arg(args, "status"))
        .ok_or_else(|| invalid(server, text_arg(args, "status")))?;
    let line = args.get("line").and_then(Value::as_u64).unwrap_or(0);
    let note = text_arg(args, "note");
    let target = json!({ "vault": args["vault"], "path": note });
    modify(server, &target, false, |server, content| {
        let changed = || {
            server
                .host
                .message("mcp.error.task_changed", &[("path", note)])
        };
        let all = parse_note(std::path::Path::new(note), content);
        let task = all
            .iter()
            .find(|t| t.line as u64 == line)
            .filter(|t| {
                t.description == text_arg(args, "expected").trim()
                    || t.raw.trim() == text_arg(args, "expected").trim()
            })
            .ok_or_else(changed)?;
        let change = tasks::set_status(&task.raw, status, today().date())
            .map_err(|_| invalid(server, text_arg(args, "status")))?;
        apply_edits(content, &[LineEdit::new(task, change.into_lines())]).map_err(|_| changed())
    })
}
