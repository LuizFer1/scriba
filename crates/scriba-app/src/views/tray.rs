//! Bandeja do sistema e respostas às notificações.

use gpui_kit::*;
use scriba_features::time::pomodoro::Status;

use super::host::{self, TrayCommand, TrayItem, TrayModel};
use super::timers::{self, announce, phase_name};
use super::timers_panel::TIMERS_VIEW;
use super::tracking::{self, stop_tracking, task_title};
use super::{alarm_notice, alarms, system};
use crate::i18n::{t, tf};

/// Liga o menu da bandeja e os cliques nas notificações.
pub(super) fn register(cx: &mut App) {
    cx.on_system_notification_response(handle_response);
    // Adiados: a ação pode chegar com a janela já em atualização.
    cx.on_action(|_: &system::OpenApp, cx| cx.defer(host::show_main_window));
    cx.on_action(|_: &system::ToggleTimer, cx| cx.defer(toggle_timer));
    cx.on_action(|_: &system::TogglePomodoro, cx| cx.defer(toggle_pomodoro));
    cx.on_action(|_: &system::TrayStatus, _| {});
    cx.on_action(|_: &system::QuitApp, cx| cx.defer(host::quit));
}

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

/// O que a bandeja mostra agora.
pub fn tray_model(cx: &App) -> TrayModel {
    let tracker = tracking::shared(cx);
    let tracker = tracker.read(cx);
    let timers = timers::shared(cx);
    let timers = timers.read(cx);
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

fn handle_response(response: SystemNotificationResponse, cx: &mut App) {
    let alarms = alarms::shared(cx);
    let Some(key) = alarms.read(cx).key_of(&response.tag) else {
        show_view(cx, TIMERS_VIEW);
        return;
    };
    let Some(action) = response.action_id.as_deref().and_then(alarm_notice::act_of) else {
        show_view(cx, TIMERS_VIEW);
        return;
    };
    alarm_notice::act(action, &key, cx);
}
