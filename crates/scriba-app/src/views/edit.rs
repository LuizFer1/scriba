//! Mudanças em tarefas: sempre uma edição de linha calculada sobre o texto
//! atual da nota (a aba ou o arquivo), sem tocar no resto dela.

use std::collections::HashSet;
use std::path::Path;

use gpui_kit::{Context, Window};
use jiff::civil::Date;
use scriba_core::tasks::{
    FieldEdit, LineEdit, Task, TaskError, apply_edits, new_id, parse_note, set_description,
    set_fields, toggle_status,
};
use scriba_core::vault::VaultPath;

use super::{Services, host};
use crate::workspace::Workspace;
use crate::workspace::fs::FsError;
use crate::workspace::tabs::Tab;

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
        .edit_note(
            &key.path,
            |source| match rewrite(source, key, change, today) {
                Ok((text, applied)) => {
                    outcome = Ok(applied);
                    written = Some(text.clone());
                    text
                }
                Err(error) => {
                    outcome = Err(error);
                    source.to_owned()
                }
            },
            window,
            cx,
        )
        .map_err(EditError::File)?;
    if let Some(text) = written {
        let scan = cx.global::<Services>().scan.clone();
        scan.update(cx, |scan, cx| scan.put(&key.path, &text, cx));
    }
    outcome
}

/// O `id` da tarefa, criado na primeira vez que é preciso (D16). Devolve também
/// a chave da linha como ficou.
pub fn ensure_id(
    workspace: &mut Workspace,
    key: &TaskKey,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(String, TaskKey), EditError> {
    let scan = cx.global::<Services>().scan.clone();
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
    let mut ids: HashSet<String> = scan.read(cx).ids();
    ids.extend(tasks.iter().filter_map(|task| task.fields.id.clone()));
    let id = new_id(&ids);
    let applied = edit_task(
        workspace,
        &current,
        &TaskChange::Fields(vec![FieldEdit::Id(Some(id.clone()))]),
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
