//! Focar numa tarefa e criar um lembrete dela, pela lista de tarefas.

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_features::tasks::Task;

use super::new_alarm_dialog;
use crate::timers;
use scriba_plugin_tasks::edit;
use scriba_plugin_tasks::task_panel::extend::{self, Look, Place, Target, TaskAction};
use scriba_shell::plugins::Registrar;
use scriba_shell::ui::notice::notice;

pub(super) fn register(cx: &mut Registrar) {
    extend::register_task_action(
        cx,
        TaskAction {
            id: "focus",
            order: 10,
            place: Place::Row,
            key: None,
            look: |_, _| idle(IconName::Clock, "pomodoro.link"),
            run: focus,
            watch: |cx| {
                let timers = timers::shared(cx);
                cx.observe(&timers, |_, _, cx| cx.notify())
            },
        },
    );
    extend::register_task_action(
        cx,
        TaskAction {
            id: "dates-remind",
            order: 20,
            place: Place::Dates,
            key: None,
            look: |_, _| idle(IconName::Bell, "alarm.remind"),
            run: remind,
            // O botão não muda.
            watch: |_| Subscription::new(|| {}),
        },
    );
}

fn idle(icon: IconName, tooltip: &'static str) -> Look {
    Look {
        icon,
        tooltip,
        running: false,
    }
}

/// Liga o pomodoro à tarefa, dando a ela um `id` se ainda não tem.
fn focus(target: &Target, window: &mut Window, cx: &mut App) {
    let result = target.workspace.update(cx, |workspace, cx| {
        edit::ensure_id(workspace, &target.key, window, cx)
    });
    match result {
        Ok(Ok((id, key))) => {
            let note = Some(key.path.as_str().to_owned());
            let alert =
                timers::shared(cx).update(cx, |timers, cx| timers.set_task(Some(id), note, cx));
            timers::announce(alert.into_iter().collect(), cx);
            notice(window, cx, "pomodoro.linked_notice");
        }
        Ok(Err(error)) => notice(window, cx, error.key()),
        Err(_) => {}
    }
}

/// Abre o diálogo de alarme avulso com o título e o dia da tarefa.
fn remind(target: &Target, window: &mut Window, cx: &mut App) {
    let Task { description, .. } = &target.task;
    new_alarm_dialog(description.clone(), target.date, window, cx);
}
