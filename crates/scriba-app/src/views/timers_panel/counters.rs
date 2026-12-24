//! Contagens regressivas e o cronômetro avulso: linhas iguais, com ícone,
//! rótulo, tempo, pausar ou retomar e remover ou zerar.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_features::time::timers::CountdownStatus;

use super::{TimersPanel, counter_row, paused_tag, row_button, section, small_field, text_button};
use crate::app::zoomed;
use crate::i18n::t;
use crate::theme::metrics::{SPACE_1, SPACE_1P5, TIMER_BUTTON, TIMER_MINUTES_FIELD};
use crate::ui::time::{clock, countdown_clock};
use crate::views::host;

fn pause_icon(running: bool) -> IconName {
    if running {
        IconName::Pause
    } else {
        IconName::Play
    }
}

impl TimersPanel {
    pub(super) fn render_countdowns(&self, cx: &mut Context<Self>) -> Div {
        let now = host::now(cx).timestamp();
        let theme = cx.theme();
        let (foreground, secondary) = (theme.foreground, theme.secondary_foreground);
        let countdowns: Vec<(CountdownStatus, i64, Option<String>)> = self
            .services
            .timers
            .read(cx)
            .countdowns()
            .iter()
            .map(|countdown| {
                (
                    countdown.status(),
                    countdown.remaining_seconds(now),
                    countdown.label.clone(),
                )
            })
            .collect();
        let rows = countdowns
            .into_iter()
            .enumerate()
            .map(|(index, (status, remaining, label))| {
                let running = status == CountdownStatus::Running;
                let paused = status == CountdownStatus::Paused;
                let tooltip = if running {
                    "time.countdown.pause"
                } else {
                    "time.countdown.resume"
                };
                counter_row(IconName::Hourglass, running, cx)
                    .debug_selector(move || format!("countdown-{index}"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(foreground)
                            .child(label.unwrap_or_default()),
                    )
                    .when(paused, |row| row.child(paused_tag(cx)))
                    .child(
                        div()
                            .text_color(if paused { secondary } else { foreground })
                            .child(countdown_clock(remaining)),
                    )
                    .child(
                        row_button(
                            ("countdown-toggle", index),
                            pause_icon(running),
                            tooltip,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.services
                                .timers
                                .update(cx, |timers, cx| timers.toggle_countdown(index, cx));
                        })),
                    )
                    .child(
                        row_button(
                            ("countdown-remove", index),
                            IconName::Trash,
                            "pomodoro.countdown.remove",
                            true,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.services
                                .timers
                                .update(cx, |timers, cx| timers.remove_countdown(index, cx));
                        })),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        let form = div()
            .h_flex()
            .gap(zoomed(cx, SPACE_1P5))
            .child(
                div()
                    .flex_none()
                    .w(zoomed(cx, TIMER_MINUTES_FIELD))
                    .child(small_field(&self.minutes, cx)),
            )
            .child(div().flex_1().min_w_0().child(small_field(&self.label, cx)))
            .child(
                text_button(
                    "countdown-add",
                    t("pomodoro.button.start"),
                    false,
                    TIMER_BUTTON,
                    cx,
                )
                .tooltip(t("pomodoro.countdown.add"))
                .on_click(cx.listener(|this, _, window, cx| this.add_countdown(window, cx))),
            );
        let empty = rows.is_empty();
        div()
            .v_flex()
            .child(section("pomodoro.countdown.title", None, cx))
            .child(form)
            .when(!empty, |list| {
                list.child(
                    div()
                        .v_flex()
                        .pt(zoomed(cx, SPACE_1P5))
                        .gap(zoomed(cx, SPACE_1))
                        .children(rows),
                )
            })
    }

    pub(super) fn render_stopwatch(&self, cx: &mut Context<Self>) -> Div {
        let now = host::now(cx).timestamp();
        let theme = cx.theme();
        let stopwatch = self.services.timers.read(cx).stopwatch();
        let running = stopwatch.is_running();
        let seconds = stopwatch.elapsed_seconds(now);
        let paused = !running && seconds > 0;
        let tooltip = if running {
            "time.tray.pause_stopwatch"
        } else {
            "time.tray.start_stopwatch"
        };
        let row = counter_row(IconName::Timer, running, cx)
            .debug_selector(|| "stopwatch".to_owned())
            .child(
                div()
                    .flex_1()
                    .text_color(if seconds > 0 {
                        theme.foreground
                    } else {
                        theme.secondary_foreground
                    })
                    .child(clock(seconds)),
            )
            .when(paused, |row| row.child(paused_tag(cx)))
            .child(
                row_button("stopwatch-toggle", pause_icon(running), tooltip, true, cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.services
                            .timers
                            .update(cx, |timers, cx| timers.toggle_stopwatch(cx));
                    }),
                ),
            )
            .child(
                row_button(
                    "stopwatch-reset",
                    IconName::RotateCcw,
                    "pomodoro.stopwatch.reset",
                    seconds > 0,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.services
                        .timers
                        .update(cx, |timers, cx| timers.reset_stopwatch(cx));
                })),
            );
        div()
            .v_flex()
            .child(section("pomodoro.stopwatch", None, cx))
            .child(row)
    }
}
