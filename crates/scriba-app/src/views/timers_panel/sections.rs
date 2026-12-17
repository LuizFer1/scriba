//! Seções do painel: pomodoro, contagens, cronômetro e alarmes.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::Zoned;
use scriba_core::time::alarms::{Firing, Snooze};
use scriba_core::time::pomodoro::{Phase, Pomodoro, Status};
use scriba_core::time::timers::CountdownStatus;

use super::{Setting, TimersPanel, new_alarm_dialog};
use crate::i18n::{t, tf};
use crate::views::alarms::{self, describe, name_of, when_label};
use crate::views::timers::{Timers, phase_name};
use crate::views::{countdown_clock, host, task_title};

impl TimersPanel {
    pub(super) fn render_pomodoro(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx);
        let muted = cx.theme().muted_foreground;
        let timers = self.services.timers.read(cx);
        let pomodoro = timers.pomodoro();
        let status = pomodoro.status();
        let phase = phase_name(pomodoro.phase());
        let remaining = countdown_clock(pomodoro.remaining_seconds(&now));
        let cycles = pomodoro.completed_cycles();
        let config = pomodoro.config();
        let sound = timers.sound();
        let can_log = timers.can_log();
        let task = pomodoro
            .task()
            .map(|id| task_title(cx, id).unwrap_or_else(|| id.to_owned()));
        let running = status == Status::Running;
        let next = phase_name(next_phase(pomodoro));
        let fraction = elapsed_fraction(pomodoro, &now);
        let main = match status {
            Status::Running => Button::new("pomodoro-pause")
                .small()
                .primary()
                .icon(IconName::Pause)
                .label(t("pomodoro.button.pause"))
                .on_click(cx.listener(|this, _, _, cx| this.drive(Timers::pause, cx))),
            Status::Idle | Status::Paused => Button::new("pomodoro-start")
                .small()
                .primary()
                .icon(IconName::Play)
                .label(t(if status == Status::Paused {
                    "pomodoro.button.resume"
                } else {
                    "pomodoro.button.start"
                }))
                .on_click(cx.listener(|this, _, _, cx| this.drive(Timers::start, cx))),
        };
        let stepper =
            |index: usize, label: &str, setting: Setting, value: u32, cx: &mut Context<Self>| {
                let button = |side: usize, icon: IconName, delta: i32, cx: &mut Context<Self>| {
                    Button::new(("pomodoro-step", index * 2 + side))
                        .xsmall()
                        .ghost()
                        .icon(icon)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.adjust(setting, delta, cx)),
                        )
                };
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(div().flex_1().text_caption().child(t(label)))
                    .child(button(0, IconName::Minus, -1, cx))
                    .child(div().w(px(28.)).text_center().child(value.to_string()))
                    .child(button(1, IconName::Plus, 1, cx))
            };
        let settings = self.settings_open.then(|| {
            v_flex()
                .gap_1()
                .child(stepper(
                    0,
                    "pomodoro.config.focus",
                    Setting::Focus,
                    config.focus_minutes,
                    cx,
                ))
                .child(stepper(
                    1,
                    "pomodoro.config.short",
                    Setting::ShortBreak,
                    config.short_break_minutes,
                    cx,
                ))
                .child(stepper(
                    2,
                    "pomodoro.config.long",
                    Setting::LongBreak,
                    config.long_break_minutes,
                    cx,
                ))
                .child(stepper(
                    3,
                    "pomodoro.config.every",
                    Setting::LongEvery,
                    config.long_break_every,
                    cx,
                ))
                .child(
                    Checkbox::new("pomodoro-sound")
                        .label(t("pomodoro.config.sound"))
                        .checked(sound)
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            let sound = *checked;
                            this.services
                                .timers
                                .update(cx, |timers, cx| timers.configure(config, sound, cx));
                        })),
                )
        });
        Self::section("pomodoro.section", cx)
            .child(
                div()
                    .text_3xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if running { cx.theme().primary } else { muted })
                    .child(remaining),
            )
            .child(
                h_flex()
                    .gap_1()
                    .text_caption()
                    .text_color(muted)
                    .child(phase)
                    .child("Â·")
                    .child(tf("pomodoro.next", &[("phase", &next)]))
                    .child(div().flex_1())
                    .child(tf("pomodoro.cycles", &[("count", &cycles.to_string())])),
            )
            .child(progress_bar(fraction, running, cx))
            .child(
                h_flex()
                    .gap_1()
                    .child(main)
                    .child(
                        Button::new("pomodoro-skip")
                            .small()
                            .ghost()
                            .icon(IconName::SkipForward)
                            .tooltip(t("pomodoro.skip"))
                            .on_click(cx.listener(|this, _, _, cx| this.drive(Timers::skip, cx))),
                    )
                    .child(
                        Button::new("pomodoro-stop")
                            .small()
                            .ghost()
                            .icon(IconName::Square)
                            .tooltip(t("pomodoro.stop"))
                            .on_click(cx.listener(|this, _, _, cx| this.drive(Timers::stop, cx))),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("pomodoro-settings")
                            .small()
                            .ghost()
                            .icon(IconName::Settings2)
                            .tooltip(t("pomodoro.config"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings_open = !this.settings_open;
                                cx.notify();
                            })),
                    ),
            )
            .child(match task {
                Some(task) => h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_caption()
                            .child(task),
                    )
                    .child(
                        Button::new("pomodoro-unlink")
                            .xsmall()
                            .ghost()
                            .icon(IconName::X)
                            .tooltip(t("pomodoro.unlink"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.drive(|timers, cx| timers.set_task(None, None, cx), cx)
                            })),
                    ),
                None => h_flex()
                    .text_caption()
                    .text_color(muted)
                    .child(t("pomodoro.no_task")),
            })
            .when(!can_log, |section| {
                section.child(
                    div()
                        .text_caption()
                        .text_color(muted)
                        .child(t("pomodoro.no_vault")),
                )
            })
            .children(settings)
    }

    pub(super) fn render_countdowns(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx).timestamp();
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
                counter_row(
                    countdown_clock(remaining),
                    label.unwrap_or_default(),
                    running,
                    cx,
                )
                .child(
                    Button::new(("countdown-toggle", index))
                        .xsmall()
                        .ghost()
                        .icon(if running {
                            IconName::Pause
                        } else {
                            IconName::Play
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.services
                                .timers
                                .update(cx, |timers, cx| timers.toggle_countdown(index, cx));
                        })),
                )
                .child(
                    Button::new(("countdown-remove", index))
                        .xsmall()
                        .ghost()
                        .icon(IconName::Trash)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.services
                                .timers
                                .update(cx, |timers, cx| timers.remove_countdown(index, cx));
                        })),
                )
            })
            .collect::<Vec<_>>();
        let empty = rows.is_empty();
        let start = self
            .services
            .timers
            .read(cx)
            .pomodoro()
            .config()
            .focus_minutes;
        Self::section("pomodoro.countdown.title", cx)
            .children(rows)
            .when(empty, |section| {
                section.child(empty_hint(
                    tf(
                        "pomodoro.countdown.empty",
                        &[("minutes", &start.to_string())],
                    ),
                    cx,
                ))
            })
            .child(
                h_flex()
                    .gap_1()
                    .child(div().w(px(64.)).child(Input::new(&self.minutes).small()))
                    .child(div().flex_1().child(Input::new(&self.label).small()))
                    .child(
                        Button::new("countdown-add")
                            .small()
                            .outline()
                            .icon(IconName::Plus)
                            .tooltip(t("pomodoro.countdown.add"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.add_countdown(window, cx)),
                            ),
                    ),
            )
    }

    pub(super) fn render_stopwatch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx).timestamp();
        let stopwatch = self.services.timers.read(cx).stopwatch();
        let running = stopwatch.is_running();
        let elapsed = crate::views::clock(stopwatch.elapsed_seconds(now));
        Self::section("pomodoro.stopwatch", cx).child(
            counter_row(
                elapsed,
                t("pomodoro.stopwatch.name").to_string(),
                running,
                cx,
            )
            .child(
                Button::new("stopwatch-toggle")
                    .small()
                    .ghost()
                    .icon(if running {
                        IconName::Pause
                    } else {
                        IconName::Play
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.services
                            .timers
                            .update(cx, |timers, cx| timers.toggle_stopwatch(cx));
                    })),
            )
            .child(
                Button::new("stopwatch-reset")
                    .small()
                    .ghost()
                    .icon(IconName::RotateCcw)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.services
                            .timers
                            .update(cx, |timers, cx| timers.reset_stopwatch(cx));
                    })),
            ),
        )
    }

    pub(super) fn render_firing(
        &self,
        index: usize,
        firing: Firing,
        cx: &mut Context<Self>,
    ) -> Div {
        let button =
            |slot: usize, label: SharedString, snooze: Option<Snooze>, cx: &mut Context<Self>| {
                let key = firing.key.clone();
                Button::new(("alarm-action", index * 4 + slot))
                    .xsmall()
                    .outline()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let key = key.clone();
                        this.services.alarms.update(cx, |alarms, cx| match snooze {
                            Some(snooze) => alarms.snooze(&key, snooze, cx),
                            None => alarms.dismiss(&key, cx),
                        });
                    }))
            };
        let mut body = describe(&firing, &host::now(cx)).to_string();
        if firing.earlier_missed > 0 {
            body.push(' ');
            body.push_str(&tf(
                "alarm.earlier",
                &[("count", &firing.earlier_missed.to_string())],
            ));
        }
        v_flex()
            .gap_1()
            .p_2()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .child(div().truncate().child(name_of(&firing.key)))
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .text_caption()
                    .text_color(if firing.missed {
                        cx.theme().warning
                    } else {
                        cx.theme().muted_foreground
                    })
                    .when(firing.missed, |line| {
                        line.child(Icon::new(IconName::TriangleAlert).xsmall())
                    })
                    .child(body),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .child(button(0, t("alarm.snooze5"), Some(Snooze::Five), cx))
                    .child(button(1, t("alarm.snooze10"), Some(Snooze::Ten), cx))
                    .child(button(2, t("alarm.snooze15"), Some(Snooze::Fifteen), cx))
                    .child(button(3, t("alarm.dismiss"), None, cx)),
            )
    }

    pub(super) fn render_alarms(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx);
        let alarms: &alarms::Alarms = self.services.alarms.read(cx);
        let pending = alarms.pending(&now);
        let next = alarms
            .next(&now)
            .map(|at| when_label(at.to_zoned(now.time_zone().clone()).datetime(), &now));
        let empty = pending.is_empty();
        let rows = pending
            .into_iter()
            .enumerate()
            .map(|(index, firing)| self.render_firing(index, firing, cx))
            .collect::<Vec<_>>();
        let muted = cx.theme().muted_foreground;
        Self::section("alarm.section", cx)
            .children(rows)
            .when(empty, |section| {
                section.child(
                    div()
                        .text_caption()
                        .text_color(muted)
                        .child(t("alarm.none")),
                )
            })
            .when_some(next, |section, next| {
                section.child(
                    div()
                        .text_caption()
                        .text_color(muted)
                        .child(tf("alarm.next", &[("when", &next)])),
                )
            })
            .child(
                Button::new("alarm-new")
                    .small()
                    .outline()
                    .icon(IconName::Bell)
                    .label(t("alarm.new.title"))
                    .on_click(|_, window, cx| new_alarm_dialog(String::new(), None, window, cx)),
            )
    }
}

/// A fase que vem depois da atual, como o núcleo decide ao fim dela.
fn next_phase(pomodoro: &Pomodoro) -> Phase {
    let every = pomodoro.config().long_break_every;
    match pomodoro.phase() {
        Phase::Focus if every > 0 && (pomodoro.completed_cycles() + 1).is_multiple_of(every) => {
            Phase::LongBreak
        }
        Phase::Focus => Phase::ShortBreak,
        Phase::ShortBreak | Phase::LongBreak => Phase::Focus,
    }
}

/// Quanto da fase já passou, de 0 a 1.
fn elapsed_fraction(pomodoro: &Pomodoro, now: &Zoned) -> f32 {
    let total = pomodoro.duration_seconds().max(1) as f32;
    (1.0 - pomodoro.remaining_seconds(now) as f32 / total).clamp(0.0, 1.0)
}

/// Barra fina de progresso; só a que está contando ganha a cor de destaque.
fn progress_bar(fraction: f32, running: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let color = if running {
        theme.primary
    } else {
        theme.muted_foreground
    };
    div()
        .h(px(4.))
        .w_full()
        .rounded_full()
        .bg(theme.border)
        .child(
            div()
                .h_full()
                .w(relative(fraction))
                .rounded_full()
                .bg(color),
        )
}

/// Uma linha de contagem ou cronômetro: tempo, nome e botões, todas iguais.
fn counter_row(clock: String, name: String, active: bool, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .gap_1()
        .items_center()
        .px_2()
        .py_1()
        .rounded(theme.radius)
        .when(active, |row| row.bg(theme.primary.opacity(0.08)))
        .child(
            div()
                .w(px(72.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active {
                    theme.primary
                } else {
                    theme.muted_foreground
                })
                .child(clock),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(name),
        )
}

fn empty_hint(text: SharedString, cx: &App) -> Div {
    div()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}
