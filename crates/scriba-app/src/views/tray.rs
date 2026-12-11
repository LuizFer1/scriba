//! Bandeja do sistema e respostas às notificações.

use gpui_kit::*;
use scriba_core::time::alarms::Snooze;
use scriba_core::time::pomodoro::Status;

use super::host::{self, TrayCommand, TrayItem, TrayModel};
use super::timers::phase_name;
use super::*;
use crate::i18n::{t, tf};

pub(super) fn show_view(cx: &mut App, id: &'static str) {
    host::show_main_window(cx);
    host::with_workspace(cx, |workspace, window, cx| {
        workspace.open_view(id, window, cx);
    });
}

pub(super) fn show_alarms(cx: &mut App) {
    host::with_workspace(cx, |workspace, window, cx| {
        workspace.open_view(TIMERS_VIEW, window, cx);
    });
}

/// Bandeja e comandos: cronômetro da tarefa se há uma, senão o avulso.
pub(super) fn toggle_timer(cx: &mut App) {
    let services = cx.global::<Services>().clone();
    if services.tracker.read(cx).running().is_some() {
        host::with_workspace(cx, |_, window, cx| stop_tracking(window, cx));
    } else {
        services
            .timers
            .update(cx, |timers, cx| timers.toggle_stopwatch(cx));
    }
}

pub(super) fn toggle_pomodoro(cx: &mut App) {
    let timers = cx.global::<Services>().timers.clone();
    let alert = timers.update(cx, |timers, cx| {
        if timers.pomodoro().status() == Status::Running {
            timers.pause(cx)
        } else {
            timers.start(cx)
        }
    });
    announce(alert.into_iter().collect(), cx);
}

/// O que a bandeja mostra agora.
pub fn tray_model(cx: &App) -> TrayModel {
    let services = cx.global::<Services>();
    let tracker = services.tracker.read(cx);
    let timers = services.timers.read(cx);
    let pomodoro = timers.pomodoro();
    let now = host::now(cx);
    // Em minutos: o menu não pode ser remontado a cada segundo.
    let minutes = (pomodoro.remaining_seconds(&now) + 59) / 60;
    let phase = phase_name(pomodoro.phase());
    let state: SharedString = match pomodoro.status() {
        Status::Idle => t("pomodoro.tray.idle"),
        Status::Running => tf(
            "pomodoro.tray.running",
            &[("phase", &phase), ("minutes", &minutes.to_string())],
        ),
        Status::Paused => tf("pomodoro.tray.paused", &[("phase", &phase)]),
    };
    let timer = if let Some(task) = tracker.running_task() {
        let title = task_title(cx, task).unwrap_or_else(|| task.to_owned());
        tf("time.tray.stop_task", &[("task", &title)])
    } else if timers.stopwatch().is_running() {
        t("time.tray.pause_stopwatch")
    } else {
        t("time.tray.start_stopwatch")
    };
    let item = |command, label: SharedString, enabled| TrayItem {
        command,
        label: label.into(),
        enabled,
    };
    let tooltip = if pomodoro.status() == Status::Idle {
        "Scriba".to_owned()
    } else {
        format!("Scriba — {state}")
    };
    TrayModel {
        tooltip,
        items: vec![
            item(TrayCommand::Open, t("time.tray.open"), true),
            item(TrayCommand::ToggleTimer, timer, true),
            item(TrayCommand::Status, state, false),
            item(
                TrayCommand::TogglePomodoro,
                t(match pomodoro.status() {
                    Status::Idle => "pomodoro.start",
                    Status::Running => "pomodoro.pause",
                    Status::Paused => "pomodoro.resume",
                }),
                true,
            ),
            item(TrayCommand::Quit, t("time.tray.quit"), true),
        ],
    }
}

pub(super) fn refresh_tray(cx: &mut App) {
    let model = tray_model(cx);
    let available = host::effects(cx).tray(&model, cx);
    cx.global_mut::<Runtime>().tray = available;
}

pub(super) fn anything_running(cx: &App) -> bool {
    let services = cx.global::<Services>();
    services.timers.read(cx).anything_running() || services.tracker.read(cx).running().is_some()
}

pub(super) fn handle_response(response: SystemNotificationResponse, cx: &mut App) {
    let alarms = cx.global::<Services>().alarms.clone();
    let Some(key) = alarms.read(cx).key_of(&response.tag) else {
        show_view(cx, TIMERS_VIEW);
        return;
    };
    let snooze = match response.action_id.as_deref() {
        Some("snooze5") => Some(Snooze::Five),
        Some("snooze10") => Some(Snooze::Ten),
        Some("snooze15") => Some(Snooze::Fifteen),
        Some("dismiss") => None,
        _ => {
            show_view(cx, TIMERS_VIEW);
            return;
        }
    };
    alarms.update(cx, |alarms, cx| match snooze {
        Some(snooze) => alarms.snooze(&key, snooze, cx),
        None => alarms.dismiss(&key, cx),
    });
}
