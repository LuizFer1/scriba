//! Iniciar e parar o cronômetro pela lista de tarefas, e o tempo de cada uma.

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_features::tasks::Task;

use crate::tracking::{self, start_tracking, stop_tracking};
use scriba_plugin_tasks::task_panel::extend::{self, ActionKey, Look, Place, Target, TaskAction};
use scriba_shell::plugins::Registrar;
use scriba_shell::views::host;

pub(super) fn register(cx: &mut Registrar) {
    extend::register_task_action(
        cx,
        TaskAction {
            id: "track",
            order: 0,
            place: Place::Row,
            key: Some(ActionKey {
                press: "s",
                hint: (&["S"], "tasks.key.timer"),
            }),
            look,
            run,
            watch: |cx| {
                let tracker = tracking::shared(cx);
                cx.observe(&tracker, |_, _, cx| cx.notify())
            },
        },
    );
    extend::register_task_time(cx, time);
}

fn running(task: &Task, cx: &App) -> bool {
    let tracker = tracking::shared(cx);
    task.fields.id.is_some() && task.fields.id.as_deref() == tracker.read(cx).running_task()
}

fn look(task: &Task, cx: &App) -> Look {
    let running = running(task, cx);
    let (icon, tooltip) = if running {
        (IconName::Square, "time.stop")
    } else {
        (IconName::Play, "time.start")
    };
    Look {
        icon,
        tooltip,
        running,
    }
}

fn run(target: &Target, window: &mut Window, cx: &mut App) {
    if running(&target.task, cx) {
        return stop_tracking(window, cx);
    }
    target
        .workspace
        .update(cx, |workspace, cx| {
            start_tracking(workspace, &target.key, window, cx)
        })
        .ok();
}

fn time(task: &Task, cx: &App) -> (i64, i64) {
    let running = running(task, cx);
    let tracker = tracking::shared(cx);
    let tracker = tracker.read(cx);
    let total = task.fields.id.as_deref().map_or(0, |id| tracker.total(id));
    let session = if running {
        tracker.elapsed(&host::now(cx))
    } else {
        0
    };
    (total, session)
}
