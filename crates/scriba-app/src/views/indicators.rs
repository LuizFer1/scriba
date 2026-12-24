//! Indicadores da barra de status: rastreio, pomodoro, contagem e alarmes.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::*;
use scriba_features::time::pomodoro::Status;
use scriba_features::time::timers::CountdownStatus;

use super::task_panel::TASKS_VIEW;
use super::timers::{self, phase_name};
use super::timers_panel::TIMERS_VIEW;
use super::tracking::{self, stop_tracking, task_title};
use super::tray::{show_view, toggle_pomodoro};
use super::unfinished::ask_unfinished;
use super::{alarms, host};
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::theme::metrics::{
    RADIUS_SM, SPACE_1P5, SPACE_2, STATUS_BUTTON, STATUS_CHIP, STATUS_ICON, TEXT_CAPTION,
};
use crate::ui::time::{clock, countdown_clock};

/// Um indicador: o ícone (em destaque enquanto conta) e os textos; o clique
/// abre `view`.
pub(crate) fn indicator(
    id: &'static str,
    icon: IconName,
    active: bool,
    view: &'static str,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .h_flex()
        .gap(zoomed(cx, SPACE_2))
        .cursor_pointer()
        .on_click(move |_, _, cx| cx.defer(move |cx| show_view(cx, view)))
        .child(
            Icon::new(icon)
                .size(zoomed(cx, STATUS_ICON))
                .text_color(if active {
                    theme.link
                } else {
                    theme.secondary_foreground
                }),
        )
}

/// O tempo de um indicador, no texto cheio.
pub(crate) fn time_text(text: String, cx: &App) -> Div {
    div().text_color(cx.theme().foreground).child(text)
}

/// O botão de 20 px que pausa, retoma ou para o que o indicador mostra.
pub(crate) fn indicator_button(
    id: &'static str,
    icon: IconName,
    tooltip: &str,
    cx: &App,
) -> Button {
    Button::new(id)
        .ghost()
        .size(zoomed(cx, STATUS_BUTTON))
        .px_0()
        .text_color(cx.theme().secondary_foreground)
        .child(Icon::new(icon).size(zoomed(cx, 11.)))
        .tooltip(t(tooltip))
}

/// A etiqueta de 22 px de algo que pede atenção.
fn chip(id: &'static str, icon: IconName, label: SharedString, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .h_flex()
        .h(zoomed(cx, STATUS_CHIP))
        .px(zoomed(cx, SPACE_2))
        .gap(zoomed(cx, SPACE_1P5))
        .rounded(px(RADIUS_SM + 1.))
        .cursor_pointer()
        .child(Icon::new(icon).size(zoomed(cx, STATUS_ICON)))
        .child(label)
}

fn pause_icon(running: bool) -> IconName {
    if running {
        IconName::Pause
    } else {
        IconName::Play
    }
}

pub(super) fn tracking_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let tracker = tracking::shared(cx);
    let tracker = tracker.read(cx);
    if tracker.unfinished().is_some() {
        let warning = cx.theme().warning;
        return Some(
            chip(
                "status-unfinished",
                IconName::TriangleAlert,
                t("time.unfinished.title"),
                cx,
            )
            .border_1()
            .border_color(warning)
            .text_color(warning)
            .text_size(zoomed(cx, TEXT_CAPTION))
            .on_click(|_, _, cx| cx.defer(ask_unfinished))
            .into_any_element(),
        );
    }
    let task = tracker.running_task()?.to_owned();
    let elapsed = clock(tracker.elapsed(&host::now(cx)));
    let title = task_title(cx, &task).unwrap_or(task);
    Some(
        indicator("status-tracking", IconName::Timer, true, TASKS_VIEW, cx)
            .child(time_text(elapsed, cx))
            .child(div().max_w(px(260.)).truncate().child(title))
            .child(
                indicator_button("status-stop", IconName::Square, "time.stop", cx)
                    .on_click(|_, window, cx| stop_tracking(window, cx)),
            )
            .into_any_element(),
    )
}

pub(super) fn pomodoro_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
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

pub(super) fn countdown_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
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

pub(super) fn alarm_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let now = host::now(cx);
    let count = alarms::shared(cx).read(cx).pending(&now).len();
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
