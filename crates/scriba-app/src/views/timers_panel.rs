//! Painel compacto de pomodoro, contagens, cronômetro e alarmes, e o diálogo
//! de um alarme novo.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::calendar::Date as PickerDate;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::date_picker::{DatePicker, DatePickerState};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::{Date, Time};
use scriba_core::time::alarms::{Firing, Snooze};
use scriba_core::time::pomodoro::{PomodoroConfig, Status};
use scriba_core::time::timers::CountdownStatus;

use super::alarms::{self, create_alarm, describe, name_of};
use super::timers::{Alert, Timers, phase_name};
use super::{Services, announce, countdown_clock, host, notice, task_title};
use crate::i18n::{t, tf};
use crate::workspace::panels::PanelContext;

/// Abre o diálogo de um alarme novo, já com título e dia se conhecidos.
pub fn new_alarm_dialog(title: String, date: Option<Date>, window: &mut Window, cx: &mut App) {
    let name = cx.new(|cx| InputState::new(window, cx).placeholder(t("alarm.new.name")));
    name.update(cx, |input, cx| {
        input.set_value(title, window, cx);
        input.focus(window, cx);
    });
    let now = host::now(cx);
    let day = cx.new(|cx| DatePickerState::new(window, cx).date_format("%Y-%m-%d"));
    let date = date.unwrap_or_else(|| now.date());
    day.update(cx, |day, cx| {
        day.set_date(PickerDate::Single(Some(host::to_picker(date))), window, cx)
    });
    // A próxima hora cheia, para o padrão não ficar no passado.
    let hour = format!("{:02}:00", (i32::from(now.hour()) + 1) % 24);
    let time = cx.new(|cx| InputState::new(window, cx).placeholder("HH:MM"));
    time.update(cx, |input, cx| input.set_value(hour, window, cx));

    let submit = {
        let (name, day, time) = (name.clone(), day.clone(), time.clone());
        move |window: &mut Window, cx: &mut App| -> bool {
            let date = match day.read(cx).date() {
                PickerDate::Single(date) | PickerDate::Range(date, _) => {
                    date.map(host::from_picker)
                }
            };
            let at = Time::strptime("%H:%M", time.read(cx).value().trim()).ok();
            let (Some(date), Some(at)) = (date, at) else {
                notice(window, cx, "alarm.new.invalid");
                return false;
            };
            let title = name.read(cx).value().to_string();
            let Some(workspace) = host::workspace(cx) else {
                return true;
            };
            let created = workspace.update(cx, |workspace, cx| {
                create_alarm(workspace, &title, date.to_datetime(at), window, cx)
            });
            match created {
                Ok(Ok(_)) => {
                    notice(window, cx, "alarm.new.created");
                    true
                }
                _ => {
                    notice(window, cx, "alarm.new.failed");
                    false
                }
            }
        }
    };

    window.open_dialog(cx, move |dialog, _, _| {
        let (name, day, time) = (name.clone(), day.clone(), time.clone());
        let confirm = submit.clone();
        let click = submit.clone();
        dialog
            .title(t("alarm.new.title"))
            .w(px(360.))
            .content(move |content, _, _| {
                content.child(
                    v_flex().gap_2().child(Input::new(&name)).child(
                        h_flex()
                            .gap_2()
                            .child(div().flex_1().child(DatePicker::new(&day)))
                            .child(div().w(px(90.)).child(Input::new(&time))),
                    ),
                )
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("alarm-cancel")
                            .label(t("tasks.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("alarm-create")
                            .primary()
                            .label(t("alarm.new.create"))
                            .on_click(move |_, window, cx| {
                                if click(window, cx) {
                                    window.close_dialog(cx);
                                }
                            }),
                    ),
            )
            .on_ok(move |_, window, cx| confirm(window, cx))
    });
}

#[derive(Clone, Copy)]
enum Setting {
    Focus,
    ShortBreak,
    LongBreak,
    LongEvery,
}

pub struct TimersPanel {
    services: Services,
    minutes: Entity<InputState>,
    label: Entity<InputState>,
    settings_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl TimersPanel {
    pub fn new(_: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let services = cx.global::<Services>().clone();
        let minutes =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("pomodoro.countdown.minutes")));
        let label =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("pomodoro.countdown.label")));
        let subscriptions = vec![
            cx.observe(&services.timers, |_, _, cx| cx.notify()),
            cx.observe(&services.alarms, |_, _, cx| cx.notify()),
            cx.observe(&services.scan, |_, _, cx| cx.notify()),
        ];
        Self {
            services,
            minutes,
            label,
            settings_open: false,
            _subscriptions: subscriptions,
        }
    }

    fn drive(
        &mut self,
        act: impl FnOnce(&mut Timers, &mut Context<Timers>) -> Option<Alert>,
        cx: &mut Context<Self>,
    ) {
        let alert = self.services.timers.update(cx, act);
        announce(alert.into_iter().collect(), cx);
    }

    fn adjust(&mut self, setting: Setting, delta: i32, cx: &mut Context<Self>) {
        let timers = self.services.timers.read(cx);
        let mut config: PomodoroConfig = timers.pomodoro().config();
        let sound = timers.sound();
        let value = match setting {
            Setting::Focus => &mut config.focus_minutes,
            Setting::ShortBreak => &mut config.short_break_minutes,
            Setting::LongBreak => &mut config.long_break_minutes,
            Setting::LongEvery => &mut config.long_break_every,
        };
        *value = value.saturating_add_signed(delta);
        self.services
            .timers
            .update(cx, |timers, cx| timers.configure(config, sound, cx));
    }

    fn add_countdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let minutes = self
            .minutes
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|minutes| (1..=24 * 60).contains(minutes));
        let Some(minutes) = minutes else {
            return notice(window, cx, "pomodoro.countdown.invalid");
        };
        let label = self.label.read(cx).value().trim().to_owned();
        let label = (!label.is_empty()).then_some(label);
        self.services.timers.update(cx, |timers, cx| {
            timers.add_countdown(minutes * 60, label, cx);
        });
        for input in [&self.minutes, &self.label] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    fn section(title: &str, cx: &App) -> Div {
        v_flex()
            .gap_2()
            .p_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_caption()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child(t(title)),
            )
    }

    fn render_pomodoro(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                h_flex()
                    .justify_between()
                    .items_end()
                    .child(
                        div()
                            .text_3xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(remaining),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .text_caption()
                            .text_color(muted)
                            .child(phase)
                            .child(tf("pomodoro.cycles", &[("count", &cycles.to_string())])),
                    ),
            )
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

    fn render_countdowns(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx).timestamp();
        let muted = cx.theme().muted_foreground;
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
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(status == CountdownStatus::Finished, |text| {
                                text.text_color(cx.theme().primary)
                            })
                            .child(countdown_clock(remaining)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_caption()
                            .text_color(muted)
                            .child(label.unwrap_or_default()),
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
        Self::section("pomodoro.countdown.title", cx)
            .children(rows)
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

    fn render_stopwatch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx).timestamp();
        let stopwatch = self.services.timers.read(cx).stopwatch();
        let running = stopwatch.is_running();
        let elapsed = super::clock(stopwatch.elapsed_seconds(now));
        Self::section("pomodoro.stopwatch", cx).child(
            h_flex()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(elapsed),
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

    fn render_firing(&self, index: usize, firing: Firing, cx: &mut Context<Self>) -> Div {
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
        let mut body = describe(&firing).to_string();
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
                div()
                    .text_caption()
                    .text_color(if firing.missed {
                        cx.theme().warning
                    } else {
                        cx.theme().muted_foreground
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

    fn render_alarms(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx);
        let alarms: &alarms::Alarms = self.services.alarms.read(cx);
        let pending = alarms.pending(&now);
        let next = alarms.next(&now).map(|at| {
            at.to_zoned(now.time_zone().clone())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        });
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

impl Render for TimersPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("timers")
            .size_full()
            .overflow_y_scroll()
            .text_sm()
            .child(self.render_pomodoro(cx))
            .child(self.render_countdowns(cx))
            .child(self.render_stopwatch(cx))
            .child(self.render_alarms(cx))
    }
}
