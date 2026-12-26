//! A tarefa que `scriba task add` e `scriba://task` pedem para gravar.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_features::tasks::append_task;

use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::external::{
    TaskToAdd, default_note, has_default_note, register_task_request,
};
use scriba_shell::workspace::external_dialog::Confirm;
use scriba_shell::workspace::file_kinds::file_kinds;
use scriba_shell::workspace::fs::FsError;

pub(crate) fn register(cx: &mut Registrar) {
    register_task_request(cx, task_requested);
}

/// A linha vai para a nota pedida, ou para a padrão. Vindo de link, só o
/// aceite grava (e só ele cria a nota diária).
fn task_requested(
    workspace: &mut Workspace,
    task: TaskToAdd,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(fs) = workspace.fs(cx) else {
        return;
    };
    let TaskToAdd {
        text,
        note,
        due,
        from_link,
    } = task;
    let due_date = due.as_deref().and_then(|due| due.parse().ok());
    // Só confere o texto e o prazo; a linha de verdade sai de `edit_note`.
    let Ok(line) = append_task("", &text, due_date) else {
        let message = t("external.task_invalid");
        return window.push_notification(Notification::warning(message), cx);
    };
    let target = match note.as_deref() {
        None if !has_default_note(cx) => {
            let message = t("external.task_needs_note");
            return window.push_notification(Notification::warning(message), cx);
        }
        None => None,
        Some(name) => match fs.vault().find_note(name, &file_kinds(cx).extensions()) {
            Ok(Some(found)) if found.is_note() => Some(found),
            _ => return workspace.warn_not_found(name, window, cx),
        },
    };
    if !from_link {
        return add_task(workspace, target, &text, due_date, window, cx);
    }
    let confirm = Confirm {
        title: "external.task_title",
        warning: "external.task_warning",
        rows: vec![
            ("external.new_vault", fs.root().display().to_string()),
            (
                "external.new_path",
                target.as_ref().map_or_else(
                    || t("external.task_daily").to_string(),
                    |note| note.as_str().to_owned(),
                ),
            ),
            (
                "external.task_due",
                due.unwrap_or_else(|| t("external.task_no_due").to_string()),
            ),
        ],
        body: line.trim_end().to_owned(),
        ok: "external.task_confirm",
    };
    let accept = move |this: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
        add_task(this, target.clone(), &text, due_date, window, cx)
    };
    workspace.confirm_external(confirm, accept, window, cx);
}

/// Acrescenta a tarefa ao fim da nota (a padrão, sem nota) por `edit_note`.
fn add_task(
    workspace: &mut Workspace,
    note: Option<VaultPath>,
    text: &str,
    due: Option<jiff::civil::Date>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let path = match note {
        Some(path) => path,
        None => match default_note(workspace, window, cx) {
            Some(path) => path,
            None => return,
        },
    };
    let change =
        |current: &str| append_task(current, text, due).unwrap_or_else(|_| current.to_owned());
    match workspace.edit_note(&path, change, window, cx) {
        Ok(()) => {}
        Err(FsError::Conflict) => {
            let message = tf("external.task_blocked", &[("note", path.as_str())]);
            window.push_notification(Notification::warning(message), cx);
        }
        Err(error) => workspace.report(error, window, cx),
    }
}
