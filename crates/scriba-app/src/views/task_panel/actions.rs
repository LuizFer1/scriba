//! Ações do painel de tarefas: aplicar mudanças, renomear, abrir e
//! rodar as ações de outras features.

use super::extend::{Target, TaskAction};
use super::*;

impl TaskPanel {
    /// Aplica uma mudança pela janela principal.
    pub(super) fn apply(
        &mut self,
        key: &TaskKey,
        change: TaskChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let result = self.workspace.update(cx, |workspace, cx| {
            edit::edit_task(workspace, key, &change, window, cx)
        });
        match result {
            Ok(Ok(applied)) => {
                if applied.unsupported_rule.is_some() {
                    notice(window, cx, "tasks.notice.rule");
                }
                if applied.delete_requested {
                    notice(window, cx, "tasks.notice.kept");
                }
                true
            }
            Ok(Err(error)) => {
                notice(window, cx, error.key());
                self.rebuild(cx);
                false
            }
            Err(_) => false,
        }
    }

    pub(super) fn open_task(&mut self, task: &Task, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        self.selected = Some(key.clone());
        let found = (!task.description.is_empty()).then(|| task.description.clone());
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.open_line(&key.path, key.line, found.as_deref(), window, cx);
            })
            .ok();
    }

    pub(super) fn rename(&mut self, task: &Task, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        let input = cx.new(|cx| InputState::new(window, cx));
        let description = task.description.clone();
        input.update(cx, |input, cx| {
            input.set_value(description, window, cx);
            input.focus(window, cx);
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.finish_rename(true, window, cx);
            }
        });
        self.selected = Some(key.clone());
        self.renaming = Some(Rename {
            key,
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    pub(super) fn finish_rename(
        &mut self,
        save: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rename) = self.renaming.take() else {
            return;
        };
        if save {
            let text = rename.input.read(cx).value().trim().to_owned();
            let unchanged = self
                .tasks()
                .any(|(_, task)| same_place(&rename.key, task) && task.description == text);
            if !unchanged && !text.is_empty() {
                self.apply(&rename.key, TaskChange::Description(text), window, cx);
            }
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Executa a ação de outra feature sobre a tarefa.
    pub(super) fn run_action(
        &mut self,
        action: TaskAction,
        task: &Task,
        date: Option<Date>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        // Uma ação com tecla age sobre a escolhida: ao começar, a linha é escolhida.
        if action.key.is_some() && !(action.look)(task, cx).running {
            self.selected = Some(key.clone());
        }
        let target = Target {
            workspace: self.workspace.clone(),
            key,
            task: task.clone(),
            date,
        };
        (action.run)(&target, window, cx);
    }
}
