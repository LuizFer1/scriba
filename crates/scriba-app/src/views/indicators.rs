//! Indicadores da barra de status: rastreio, pomodoro, contagem e alarmes.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::*;
use scriba_core::time::pomodoro::Status;
use scriba_core::time::timers::CountdownStatus;

use super::host;
use super::timers::phase_name;
use super::tray::{show_view, toggle_pomodoro};
use super::*;
use crate::i18n::{t, tf};

/// Um indicador da barra de status: ícone, texto e um botão.
fn indicator(
    id: &'static str,
    icon: IconName,
    text: String,
    active: bool,
    view: &'static str,
    cx: &mut App,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .gap_1p5()
        .items_center()
        .text_caption()
        .text_color(if active {
            cx.theme().primary
        } else {
            cx.theme().muted_foreground
        })
        .cursor_pointer()
        .on_click(move |_, _, cx| cx.defer(move |cx| show_view(cx, view)))
        .child(Icon::new(icon).xsmall())
        .child(div().max_w(px(260.)).truncate().child(text))
}

pub(super) fn tracking_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let tracker = cx.global::<Services>().tracker.read(cx);
    if tracker.unfinished().is_some() {
        return Some(
            Button::new("status-unfinished")
                .xsmall()
                .outline()
                .label(t("time.unfinished.title"))
                .on_click(|_, _, cx| cx.defer(ask_unfinished))
                .into_any_element(),
        );
    }
    let task = tracker.running_task()?.to_owned();
    let elapsed = clock(tracker.elapsed(&host::now(cx)));
    let title = task_title(cx, &task).unwrap_or(task);
    Some(
        h_flex()
            .gap_1()
            .items_center()
            .child(indicator(
                "status-tracking",
                IconName::Timer,
                format!("{elapsed}  {title}"),
                true,
                TASKS_VIEW,
                cx,
            ))
            .child(
                Button::new("status-stop")
                    .xsmall()
                    .ghost()
                    .icon(IconName::Square)
                    .tooltip(t("time.stop"))
                    .on_click(|_, window, cx| stop_tracking(window, cx)),
            )
            .into_any_element(),
    )
}

pub(super) fn pomodoro_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let now = host::now(cx);
    let timers = cx.global::<Services>().timers.read(cx);
    let pomodoro = timers.pomodoro();
    let status = pomodoro.status();
    if status == Status::Idle {
        return None;
    }
    let text = format!(
        "{}  {}",
        phase_name(pomodoro.phase()),
        countdown_clock(pomodoro.remaining_seconds(&now))
    );
    let running = status == Status::Running;
    Some(
        h_flex()
            .gap_1()
            .items_center()
            .child(indicator(
                "status-pomodoro",
                IconName::Clock,
                text,
                running,
                TIMERS_VIEW,
                cx,
            ))
            .child(
                Button::new("status-pomodoro-toggle")
                    .xsmall()
                    .ghost()
                    .icon(if running {
                        IconName::Pause
                    } else {
                        IconName::Play
                    })
                    .tooltip(t(if running {
                        "pomodoro.pause"
                    } else {
                        "pomodoro.resume"
                    }))
                    .on_click(|_, _, cx| cx.defer(toggle_pomodoro)),
            )
            .into_any_element(),
    )
}

pub(super) fn countdown_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let now = host::now(cx).timestamp();
    let timers = cx.global::<Services>().timers.clone();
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
    Some(
        h_flex()
            .gap_1()
            .items_center()
            .child(indicator(
                "status-countdown",
                IconName::Hourglass,
                countdown_clock(remaining),
                running,
                TIMERS_VIEW,
                cx,
            ))
            .child(
                div()
                    .debug_selector(|| "status-countdown-toggle".to_owned())
                    .child(
                        Button::new("status-countdown-toggle")
                            .xsmall()
                            .ghost()
                            .icon(if running {
                                IconName::Pause
                            } else {
                                IconName::Play
                            })
                            .tooltip(t(if running {
                                "time.countdown.pause"
                            } else {
                                "time.countdown.resume"
                            }))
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
    let count = cx.global::<Services>().alarms.read(cx).pending(&now).len();
    if count == 0 {
        return None;
    }
    Some(
        indicator(
            "status-alarms",
            IconName::Bell,
            tf(
                if count == 1 {
                    "alarm.indicator.one"
                } else {
                    "alarm.indicator.other"
                },
                &[("count", &count.to_string())],
            )
            .to_string(),
            false,
            TIMERS_VIEW,
            cx,
        )
        .text_color(cx.theme().warning)
        .into_any_element(),
    )
}
