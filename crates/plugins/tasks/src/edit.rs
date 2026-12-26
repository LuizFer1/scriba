//! Mudanças em tarefas: sempre uma edição de linha calculada sobre o texto
//! atual da nota (a aba ou o arquivo), sem tocar no resto dela.

use std::collections::HashSet;
use std::path::Path;

use gpui_kit::{Context, Window};
use jiff::civil::Date;
use scriba_core::ids::new_id;
use scriba_core::vault::VaultPath;
use scriba_features::tasks::{
    FieldEdit, LineEdit, Task, TaskError, add_dependency, apply_edits, parse_note,
    remove_dependency, set_description, set_fields, toggle_status,
};

use crate::task_facts;
use scriba_shell::views::{host, vault_scan};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::fs::FsError;
use scriba_shell::workspace::tabs::Tab;

/// O que identifica uma tarefa entre uma leitura e outra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskKey {
    pub path: VaultPath,
    /// A partir de 1.
    pub line: usize,
    pub raw: String,
}

impl TaskKey {
    pub fn of(task: &Task) -> Option<Self> {
        Some(Self {
            path: VaultPath::new(task.path.to_str()?).ok()?,
            line: task.line,
            raw: task.raw.clone(),
        })
    }

    /// A mesma linha; se ela se repete, a mais próxima de onde estava.
    pub fn find<'a>(&self, tasks: &'a [Task]) -> Option<&'a Task> {
        tasks
            .iter()
            .filter(|task| task.raw == self.raw)
            .min_by_key(|task| task.line.abs_diff(self.line))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskChange {
    Toggle,
    Description(String),
    Fields(Vec<FieldEdit>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// Regra de repetição que não deu para aplicar.
    pub unsupported_rule: Option<String>,
    /// A tarefa pede `onCompletion:: delete`; a linha concluída foi mantida.
    pub delete_requested: bool,
    /// A linha da tarefa depois da mudança.
    pub raw: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum EditError {
    /// A linha mudou desde que foi lida.
    Stale,
    /// A aba tem um conflito ou uma gravação que falhou.
    Blocked,
    NotReady,
    Task(TaskError),
    File(FsError),
}

impl EditError {
    /// Chave da mensagem em `locales/`.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Stale => "tasks.error.stale",
            Self::Blocked => "tasks.error.blocked",
            Self::NotReady => "tasks.error.not_ready",
            Self::Task(_) => "tasks.error.invalid",
            Self::File(_) => "tasks.error.file",
        }
    }
}

/// A parte pura: o texto novo de `source` com a mudança na tarefa `key`.
pub fn rewrite(
    source: &str,
    key: &TaskKey,
    change: &TaskChange,
    today: Date,
) -> Result<(String, Applied), EditError> {
    let tasks = parse_note(Path::new(key.path.as_str()), source);
    let task = key.find(&tasks).ok_or(EditError::Stale)?;
    let mut applied = Applied::default();
    let lines = match change {
        TaskChange::Toggle => {
            let change = toggle_status(&task.raw, today).map_err(EditError::Task)?;
            applied.unsupported_rule = change.unsupported_rule.clone();
            applied.delete_requested = change.delete_requested;
            change.into_lines()
        }
        TaskChange::Description(text) => {
            vec![set_description(&task.raw, text).map_err(EditError::Task)?]
        }
        TaskChange::Fields(edits) => {
            vec![set_fields(&task.raw, edits).map_err(EditError::Task)?]
        }
    };
    applied.raw = lines.first().cloned().unwrap_or_default();
    let text = apply_edits(source, &[LineEdit::new(task, lines)]).map_err(|_| EditError::Stale)?;
    Ok((text, applied))
}

/// Aplica a mudança pela janela, para que abas e índices fiquem em dia.
pub fn edit_task(
    workspace: &mut Workspace,
    key: &TaskKey,
    change: &TaskChange,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<Applied, EditError> {
    write_task(workspace, key, change, None, window, cx)
}

/// `keep` é um trecho novo que o desfazer não pode tirar.
fn write_task(
    workspace: &mut Workspace,
    key: &TaskKey,
    change: &TaskChange,
    keep: Option<String>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<Applied, EditError> {
    // Mexer numa aba em conflito apagaria a escolha que o usuário ainda deve.
    let blocked = workspace.tab_ids().into_iter().any(|id| {
        workspace
            .tab(id)
            .and_then(Tab::note)
            .is_some_and(|note| note.path == key.path && (note.blocked || note.failed))
    });
    if blocked {
        return Err(EditError::Blocked);
    }
    let today = host::today(cx);
    let mut outcome = Err(EditError::Stale);
    let mut written = None;
    workspace
        .edit_note_keeping(
            &key.path,
            |source| match rewrite(source, key, change, today) {
                Ok((text, applied)) => {
                    outcome = Ok(applied);
                    written = Some(text.clone());
                    (text, keep)
                }
                Err(error) => {
                    outcome = Err(error);
                    (source.to_owned(), None)
                }
            },
            window,
            cx,
        )
        .map_err(EditError::File)?;
    if let Some(text) = written {
        let scan = vault_scan::shared(cx);
        scan.update(cx, |scan, cx| scan.put(&key.path, &text, cx));
    }
    outcome
}

/// Faz a tarefa `from` depender da tarefa `to` (D45): escreve o `id` na nota de
/// `to`, se ela não tinha, e o `dependsOn` na de `from`. Devolve as duas como
/// ficaram, ou `None` se a dependência já existia.
pub fn link_tasks(
    workspace: &mut Workspace,
    from: &TaskKey,
    to: &TaskKey,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<Option<(TaskKey, TaskKey)>, EditError> {
    let scan = vault_scan::shared(cx);
    // Um `id` novo só é seguro conhecendo todos os do vault.
    if !scan.read(cx).is_ready() {
        return Err(EditError::NotReady);
    }
    // Primeiro a nota que ganha o `id`: se a outra falhar, sobra só um `id`.
    let mut notes = vec![to.path.clone()];
    if from.path != to.path {
        notes.push(from.path.clone());
    }
    let blocked = workspace.tab_ids().into_iter().any(|id| {
        workspace
            .tab(id)
            .and_then(Tab::note)
            .is_some_and(|note| notes.contains(&note.path) && (note.blocked || note.failed))
    });
    if blocked {
        return Err(EditError::Blocked);
    }
    let mut tasks: Vec<Task> = task_facts::tasks(scan.read(cx))
        .filter(|task| {
            notes
                .iter()
                .all(|path| Path::new(path.as_str()) != task.path)
        })
        .cloned()
        .collect();
    let (mut from_at, mut to_at) = (None, None);
    for path in &notes {
        let source = workspace.read_note(path, cx).map_err(EditError::File)?;
        let parsed = parse_note(Path::new(path.as_str()), &source);
        let position = |key: &TaskKey| {
            let found = (key.path == *path).then(|| key.find(&parsed)).flatten()?;
            let line = found.line;
            parsed.iter().position(|task| task.line == line)
        };
        from_at = from_at.or(position(from).map(|i| tasks.len() + i));
        to_at = to_at.or(position(to).map(|i| tasks.len() + i));
        tasks.extend(parsed);
    }
    let (Some(from_at), Some(to_at)) = (from_at, to_at) else {
        return Err(EditError::Stale);
    };
    let edits = add_dependency(&tasks, from_at, to_at).map_err(EditError::Task)?;
    if edits.is_empty() {
        return Ok(None);
    }
    // As linhas só são trocadas, não mudam de lugar.
    let (mut from_new, mut to_new) = (from.clone(), to.clone());
    (from_new.line, to_new.line) = (tasks[from_at].line, tasks[to_at].line);
    (from_new.raw, to_new.raw) = (tasks[from_at].raw.clone(), tasks[to_at].raw.clone());
    for path in notes {
        let own: Vec<LineEdit> = edits
            .iter()
            .filter(|edit| edit.path == Path::new(path.as_str()))
            .cloned()
            .collect();
        if own.is_empty() {
            continue;
        }
        let mut written = None;
        // O `id` novo da tarefa de destino fica mesmo que se desfaça o resto.
        let new_id =
            (path == to.path && tasks[to_at].fields.id.is_none()).then(|| tasks[to_at].line);
        workspace
            .edit_note_keeping(
                &path,
                |source| match apply_edits(source, &own) {
                    Ok(text) => {
                        written = Some(text.clone());
                        let keep = new_id.and_then(|line| {
                            let after = parse_note(Path::new(path.as_str()), &text);
                            let task = after.into_iter().find(|task| task.line == line)?;
                            task.fields.id.map(|id| id_field(&id))
                        });
                        (text, keep)
                    }
                    Err(_) => (source.to_owned(), None),
                },
                window,
                cx,
            )
            .map_err(EditError::File)?;
        let Some(text) = written else {
            return Err(EditError::Stale);
        };
        let written = parse_note(Path::new(path.as_str()), &text);
        for key in [&mut from_new, &mut to_new] {
            if key.path == path
                && let Some(task) = written.iter().find(|task| task.line == key.line)
            {
                key.raw = task.raw.clone();
            }
        }
        scan.update(cx, |scan, cx| scan.put(&path, &text, cx));
    }
    Ok(Some((from_new, to_new)))
}

/// Tira de `from` a dependência de `to`. O `id` de `to` fica.
pub fn unlink_tasks(
    workspace: &mut Workspace,
    from: &TaskKey,
    to: &TaskKey,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), EditError> {
    let mut tasks = Vec::new();
    let mut found = [None, None];
    for (slot, key) in [from, to].into_iter().enumerate() {
        let source = workspace
            .read_note(&key.path, cx)
            .map_err(EditError::File)?;
        let parsed = parse_note(Path::new(key.path.as_str()), &source);
        let line = key.find(&parsed).ok_or(EditError::Stale)?.line;
        let at = parsed.iter().position(|task| task.line == line);
        found[slot] = at.map(|at| tasks.len() + at);
        tasks.extend(parsed);
    }
    let [Some(from_at), Some(to_at)] = found else {
        return Err(EditError::Stale);
    };
    let edits = remove_dependency(&tasks, from_at, to_at).map_err(EditError::Task)?;
    if edits.is_empty() {
        return Ok(());
    }
    let depends_on: Vec<String> = {
        let id = &tasks[to_at].fields.id;
        let all = &tasks[from_at].fields.depends_on;
        all.iter()
            .filter(|dependency| Some(*dependency) != id.as_ref())
            .cloned()
            .collect()
    };
    let current = TaskKey {
        path: from.path.clone(),
        line: tasks[from_at].line,
        raw: tasks[from_at].raw.clone(),
    };
    let change = TaskChange::Fields(vec![FieldEdit::DependsOn(depends_on)]);
    edit_task(workspace, &current, &change, window, cx)?;
    Ok(())
}

/// Como o `id` é escrito na linha.
fn id_field(id: &str) -> String {
    format!("[id:: {id}]")
}

/// O `id` da tarefa, criado na primeira vez que é preciso (D16). Devolve também
/// a chave da linha como ficou.
pub fn ensure_id(
    workspace: &mut Workspace,
    key: &TaskKey,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(String, TaskKey), EditError> {
    let scan = vault_scan::shared(cx);
    // Um `id` novo só é seguro conhecendo todos os do vault.
    if !scan.read(cx).is_ready() {
        return Err(EditError::NotReady);
    }
    let source = workspace
        .read_note(&key.path, cx)
        .map_err(EditError::File)?;
    let tasks = parse_note(Path::new(key.path.as_str()), &source);
    let task = key.find(&tasks).ok_or(EditError::Stale)?;
    let current = TaskKey {
        path: key.path.clone(),
        line: task.line,
        raw: task.raw.clone(),
    };
    if let Some(id) = &task.fields.id {
        return Ok((id.clone(), current));
    }
    let mut ids: HashSet<String> = task_facts::ids(scan.read(cx));
    ids.extend(tasks.iter().filter_map(|task| task.fields.id.clone()));
    let id = new_id(&ids);
    let applied = write_task(
        workspace,
        &current,
        &TaskChange::Fields(vec![FieldEdit::Id(Some(id.clone()))]),
        Some(id_field(&id)),
        window,
        cx,
    )?;
    Ok((
        id,
        TaskKey {
            raw: applied.raw,
            ..current
        },
    ))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use scriba_core::vault::VaultPath;

    use super::{EditError, TaskChange, TaskKey, rewrite};

    fn key(line: usize, raw: &str) -> TaskKey {
        TaskKey {
            path: VaultPath::new("notas/ação.md").unwrap(),
            line,
            raw: raw.into(),
        }
    }

    const TODAY: jiff::civil::Date = date(2026, 3, 12);

    #[test]
    fn only_the_task_line_changes_and_line_endings_stay() {
        let source = "# Ação\r\n\r\n- [ ] Revisão\r\nfim sem quebra";
        let (text, applied) =
            rewrite(source, &key(3, "- [ ] Revisão"), &TaskChange::Toggle, TODAY).unwrap();
        assert_eq!(
            text,
            "# Ação\r\n\r\n- [x] Revisão [completion:: 2026-03-12]\r\nfim sem quebra"
        );
        assert_eq!(applied.raw, "- [x] Revisão [completion:: 2026-03-12]");
    }

    #[test]
    fn a_repeated_line_is_found_by_where_it_was() {
        let source = "- [ ] igual\n\n- [ ] igual\n";
        let (text, _) =
            rewrite(source, &key(3, "- [ ] igual"), &TaskChange::Toggle, TODAY).unwrap();
        assert_eq!(
            text,
            "- [ ] igual\n\n- [x] igual [completion:: 2026-03-12]\n"
        );
    }

    #[test]
    fn a_line_that_moved_is_followed_and_one_that_changed_is_refused() {
        let moved = "novo\n- [ ] a\n";
        let change = TaskChange::Description("b".into());
        let (text, _) = rewrite(moved, &key(1, "- [ ] a"), &change, TODAY).unwrap();
        assert_eq!(text, "novo\n- [ ] b\n");
        let changed = "- [ ] a mudada\n";
        assert_eq!(
            rewrite(changed, &key(1, "- [ ] a"), &change, TODAY),
            Err(EditError::Stale)
        );
        assert_eq!(
            rewrite("", &key(1, "- [ ] a"), &change, TODAY),
            Err(EditError::Stale)
        );
    }

    #[test]
    fn recurrence_and_deletion_requests_are_reported() {
        let unknown = "- [ ] a [repeat:: de vez em quando]";
        let (text, applied) =
            rewrite(unknown, &key(1, unknown), &TaskChange::Toggle, TODAY).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert_eq!(
            applied.unsupported_rule.as_deref(),
            Some("de vez em quando")
        );

        let delete = "- [ ] a [onCompletion:: delete]";
        let (text, applied) = rewrite(delete, &key(1, delete), &TaskChange::Toggle, TODAY).unwrap();
        assert!(applied.delete_requested);
        assert!(text.starts_with("- [x] a"), "a linha é mantida: {text}");
    }

    #[test]
    fn a_description_with_a_line_break_is_refused() {
        let change = TaskChange::Description("um\ndois".into());
        assert!(matches!(
            rewrite("- [ ] a", &key(1, "- [ ] a"), &change, TODAY),
            Err(EditError::Task(_))
        ));
    }
}
