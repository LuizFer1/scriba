//! Cronômetro e pomodoro no menu da bandeja, e o que eles ligam e desligam.

use gpui_kit::*;
use scriba_features::time::pomodoro::Status;

use crate::timers::{self, announce, phase_name};
use scriba_plugin_tracking::tracking::{self, stop_tracking, task_title};
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::views::host::{self, TrayEntry};

pub(super) fn register(cx: &mut Registrar) {
    let entries = [
        TrayEntry {
            id: "timer.toggle",
            order: 10,
            label: |cx| (timer_label(cx), true),
            run: toggle_timer,
            tooltip: |_| None,
        },
        TrayEntry {
            id: "pomodoro.status",
            order: 20,
            label: |cx| (pomodoro_state(cx), false),
            // Só informa; não faz nada.
            run: |_| {},
            tooltip: |cx| (pomodoro_status(cx) != Status::Idle).then(|| pomodoro_state(cx)),
        },
        TrayEntry {
            id: "pomodoro.toggle",
            order: 30,
            label: |cx| (pomodoro_action(cx), true),
            run: toggle_pomodoro,
            tooltip: |_| None,
        },
    ];
    for entry in entries {
        host::register_tray_entry(cx, entry);
    }
}

/// Bandeja e comandos: cronômetro da tarefa se há uma, senão o avulso.
fn toggle_timer(cx: &mut App) {
    if tracking::shared(cx).read(cx).running().is_some() {
        host::with_workspace(cx, |_, window, cx| stop_tracking(window, cx));
    } else {
        timers::shared(cx).update(cx, |timers, cx| timers.toggle_stopwatch(cx));
    }
}

pub(super) fn toggle_pomodoro(cx: &mut App) {
    let alert = timers::shared(cx).update(cx, |timers, cx| {
        if timers.pomodoro().status() == Status::Running {
            timers.pause(cx)
        } else {
            timers.start(cx)
        }
    });
    announce(alert.into_iter().collect(), cx);
}

fn timer_label(cx: &App) -> SharedString {
    if let Some(task) = tracking::shared(cx).read(cx).running_task() {
        let title = task_title(cx, task).unwrap_or_else(|| task.to_owned());
        tf("time.tray.stop_task", &[("task", &title)])
    } else if timers::shared(cx).read(cx).stopwatch().is_running() {
        t("time.tray.pause_stopwatch")
    } else {
        t("time.tray.start_stopwatch")
    }
}

fn pomodoro_status(cx: &App) -> Status {
    timers::shared(cx).read(cx).pomodoro().status()
}

/// A fase e, correndo, quanto falta.
fn pomodoro_state(cx: &App) -> SharedString {
    let now = host::now(cx);
    let timers = timers::shared(cx);
    let pomodoro = timers.read(cx).pomodoro();
    // Em minutos: o menu não pode ser remontado a cada segundo.
    let minutes = (pomodoro.remaining_seconds(&now) + 59) / 60;
    let phase = phase_name(pomodoro.phase());
    match pomodoro.status() {
        Status::Idle => t("pomodoro.tray.idle"),
        Status::Running => tf(
            "pomodoro.tray.running",
            &[("phase", &phase), ("minutes", &minutes.to_string())],
        ),
        Status::Paused => tf("pomodoro.tray.paused", &[("phase", &phase)]),
    }
}

fn pomodoro_action(cx: &App) -> SharedString {
    t(match pomodoro_status(cx) {
        Status::Idle => "pomodoro.start",
        Status::Running => "pomodoro.pause",
        Status::Paused => "pomodoro.resume",
    })
}
