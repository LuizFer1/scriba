//! Cronômetro avulso, pomodoro, contagem e alarmes na barra de status.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;
use scriba_features::time::pomodoro::Status;
use scriba_features::time::timers::CountdownStatus;

use super::TIMERS_VIEW;
use super::tray::toggle_pomodoro;
use crate::timers::{self, phase_name};
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::SPACE_1P5;
use scriba_shell::ui::time::{clock, countdown_clock};
use scriba_shell::views::host::{self, StatusItem};
use scriba_shell::views::indicators::{chip, indicator, indicator_button, time_text};
use scriba_shell::views::tray::show_view;

/// O que desenha um indicador.
type Render = fn(&mut Window, &mut App) -> Option<AnyElement>;

pub(super) fn register(cx: &mut Registrar) {
    let items: [(&str, u8, Render); 4] = [
        ("stopwatch", 0, stopwatch),
        ("pomodoro", 20, pomodoro),
        ("countdown", 30, countdown),
        ("alarms", 40, alarms),
    ];
    for (id, order, render) in items {
        host::register_status_item(cx, StatusItem { id, order, render });
    }
}

fn pause_icon(running: bool) -> IconName {
    if running {
        IconName::Pause
    } else {
        IconName::Play
    }
}

/// O cronômetro avulso (D18): aparece enquanto corre ou guarda um tempo.
fn stopwatch(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let timers = timers::shared(cx);
    let now = host::now(cx).timestamp();
    let stopwatch = timers.read(cx).stopwatch();
    let running = stopwatch.is_running();
    let seconds = stopwatch.elapsed_seconds(now);
    if !running && seconds == 0 {
        return None;
    }
    let tooltip = if running {
        "time.tray.pause_stopwatch"
    } else {
        "time.tray.start_stopwatch"
    };
    let toggle = indicator_button("status-stopwatch-toggle", pause_icon(running), tooltip, cx)
        .on_click(move |_, _, cx| timers.update(cx, |timers, cx| timers.toggle_stopwatch(cx)));
    Some(
        indicator(
            "status-stopwatch",
            IconName::Timer,
            running,
            TIMERS_VIEW,
            cx,
        )
        .gap(zoomed(cx, SPACE_1P5))
        .child(t("pomodoro.stopwatch"))
        .child(time_text(clock(seconds), cx))
        .child(toggle)
        .into_any_element(),
    )
}

fn pomodoro(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let now = host::now(cx);
    let timers = timers::shared(cx);
    let timers = timers.read(cx);
    let pomodoro = timers.pomodoro();
    let status = pomodoro.status();
    if status == Status::Idle {
        return None;
    }
    let running = status == Status::Running;
    let remaining = countdown_clock(pomodoro.remaining_seconds(&now));
    let tooltip = if running {
        "pomodoro.pause"
    } else {
        "pomodoro.resume"
    };
    Some(
        indicator("status-pomodoro", IconName::Clock, running, TIMERS_VIEW, cx)
            .child(phase_name(pomodoro.phase()))
            .child(time_text(remaining, cx))
            .child(
                indicator_button("status-pomodoro-toggle", pause_icon(running), tooltip, cx)
                    .on_click(|_, _, cx| cx.defer(toggle_pomodoro)),
            )
            .into_any_element(),
    )
}

fn countdown(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let now = host::now(cx).timestamp();
    let timers = timers::shared(cx);
    let (index, remaining, running) = timers
        .read(cx)
        .countdowns()
        .iter()
        .enumerate()
        .filter(|(_, countdown)| {
            matches!(
                countdown.status(),
                CountdownStatus::Running | CountdownStatus::Paused
            )
        })
        .map(|(index, countdown)| {
            let running = countdown.status() == CountdownStatus::Running;
            (index, countdown.remaining_seconds(now), running)
        })
        .min_by_key(|(_, remaining, running)| (!running, *remaining))?;
    let tooltip = if running {
        "time.countdown.pause"
    } else {
        "time.countdown.resume"
    };
    // O desenho não tem o botão; ele fica, porque pausar daqui já existia.
    Some(
        indicator(
            "status-countdown",
            IconName::Hourglass,
            running,
            TIMERS_VIEW,
            cx,
        )
        .gap(zoomed(cx, SPACE_1P5))
        .child(time_text(countdown_clock(remaining), cx))
        .child(
            div()
                .debug_selector(|| "status-countdown-toggle".to_owned())
                .child(
                    indicator_button("status-countdown-toggle", pause_icon(running), tooltip, cx)
                        .on_click(move |_, _, cx| {
                            timers.update(cx, |timers, cx| timers.toggle_countdown(index, cx));
                        }),
                ),
        )
        .into_any_element(),
    )
}

fn alarms(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let now = host::now(cx);
    let count = crate::alarms::shared(cx).read(cx).pending(&now).len();
    if count == 0 {
        return None;
    }
    let key = if count == 1 {
        "alarm.indicator.one"
    } else {
        "alarm.indicator.other"
    };
    let theme = cx.theme();
    Some(
        chip(
            "status-alarms",
            IconName::BellRing,
            tf(key, &[("count", &count.to_string())]),
            cx,
        )
        .bg(theme.ring.opacity(0.16))
        .text_color(theme.link)
        .font_semibold()
        .on_click(|_, _, cx| cx.defer(|cx| show_view(cx, TIMERS_VIEW)))
        .into_any_element(),
    )
}
