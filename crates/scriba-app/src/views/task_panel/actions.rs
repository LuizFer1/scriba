//! Ações do painel de tarefas: aplicar mudanças, renomear, abrir e cronometrar.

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

    /// Abre o diálogo de alarme avulso com o título e o dia da tarefa.
    pub(super) fn remind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.dates else {
            return;
        };
        let date = picked(&editor.due, cx).or_else(|| picked(&editor.scheduled, cx));
        let title = editor.task.description.clone();
        super::super::timers_panel::new_alarm_dialog(title, date, window, cx);
    }

    pub(super) fn toggle_tracking(
        &mut self,
        task: &Task,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let running = self
            .services
            .tracker
            .read(cx)
            .running_task()
            .map(str::to_owned);
        if running.is_some() && task.fields.id == running {
            return stop_tracking(window, cx);
        }
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        self.selected = Some(key.clone());
        self.workspace
            .update(cx, |workspace, cx| {
                start_tracking(workspace, &key, window, cx)
            })
            .ok();
    }

    pub(super) fn focus_on(&mut self, task: &Task, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = TaskKey::of(task) else {
            return;
        };
        let result = self.workspace.update(cx, |workspace, cx| {
            edit::ensure_id(workspace, &key, window, cx)
        });
        match result {
            Ok(Ok((id, key))) => {
                let note = Some(key.path.as_str().to_owned());
                let alert = self
                    .services
                    .timers
                    .update(cx, |timers, cx| timers.set_task(Some(id), note, cx));
                super::super::announce(alert.into_iter().collect(), cx);
                notice(window, cx, "pomodoro.linked_notice");
            }
            Ok(Err(error)) => notice(window, cx, error.key()),
            Err(_) => {}
        }
    }
}
