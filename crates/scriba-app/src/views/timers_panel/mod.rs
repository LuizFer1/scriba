//! Painel compacto de pomodoro, contagens, cronômetro e alarmes, e o diálogo
//! de um alarme novo.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;
use scriba_core::time::pomodoro::PomodoroConfig;

use super::timers::{Alert, Timers};
use super::{Services, announce, notice};
use crate::i18n::t;
use crate::workspace::panels::PanelContext;

mod new_alarm;
mod sections;

pub use new_alarm::new_alarm_dialog;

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
