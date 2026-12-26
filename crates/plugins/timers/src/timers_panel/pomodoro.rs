//! O pomodoro: o cartão com fase, tempo, barra e o botão principal, as
//! durações abertas pela engrenagem e a linha recolhida.

use gpui_kit::assets::IconName;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::Zoned;
use scriba_features::time::pomodoro::{Pomodoro, Status};

use super::{
    Setting, TimersPanel, counter_row, icon_button, icon_text_button, row_button, section,
};
use crate::timers::{Timers, phase_name};
use scriba_plugin_tracking::tracking::task_title;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::is_on;
use scriba_shell::theme::metrics::{
    ICON_BUTTON, RADIUS_LG, SPACE_0P5, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, TEXT_CAPTION,
    TEXT_SMALL, TIMER_CARD_PADDING, TIMER_CLOCK, TIMER_FIELD_ROW, TIMER_PROGRESS, TIMER_STEP_VALUE,
};
use scriba_shell::ui::time::countdown_clock;
use scriba_shell::views::host;

const STEPS: [(&str, Setting); 4] = [
    ("pomodoro.config.focus", Setting::Focus),
    ("pomodoro.config.short", Setting::ShortBreak),
    ("pomodoro.config.long", Setting::LongBreak),
    ("pomodoro.config.every", Setting::LongEvery),
];

impl TimersPanel {
    /// O título da seção, com os focos do dia à direita.
    pub(super) fn pomodoro_section(&self, cx: &App) -> Div {
        let cycles = self.timers.read(cx).pomodoro().completed_cycles();
        let form = if cycles == 1 { "one" } else { "other" };
        let cycles = tf(
            &format!("pomodoro.cycles.{form}"),
            &[("count", &cycles.to_string())],
        );
        section("pomodoro.section", Some(cycles), cx)
    }

    pub(super) fn render_pomodoro(&self, cx: &mut Context<Self>) -> Div {
        let now = host::now(cx);
        let theme = cx.theme();
        let (muted, secondary) = (theme.muted_foreground, theme.secondary_foreground);
        let timers = self.timers.read(cx);
        let pomodoro = timers.pomodoro();
        let status = pomodoro.status();
        let (running, idle) = (status == Status::Running, status == Status::Idle);
        let can_log = timers.can_log();
        // Sem Tarefas, não há tarefa a mostrar nem a ligar.
        let tasks = is_on(cx, "tasks");
        let task = pomodoro
            .task()
            .map(|id| task_title(cx, id).unwrap_or_else(|| id.to_owned()));
        let fraction = elapsed_fraction(pomodoro, &now);
        let head = div()
            .h_flex()
            .gap(zoomed(cx, SPACE_2))
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .font_semibold()
                    .text_color(if running { theme.link } else { secondary })
                    .child(phase_name(pomodoro.phase())),
            )
            .when(status == Status::Paused, |head| {
                head.child(super::paused_tag(cx))
            })
            .child(div().flex_1())
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .text_color(muted)
                    .child(tf(
                        "pomodoro.next",
                        &[("phase", &phase_name(pomodoro.next_phase()))],
                    )),
            );
        let remaining = div()
            .text_size(zoomed(cx, TIMER_CLOCK))
            .line_height(relative(1.))
            .font_semibold()
            .text_color(if idle { secondary } else { theme.foreground })
            .child(countdown_clock(pomodoro.remaining_seconds(&now)));
        // Sem vault, a linha diz que o foco não é registrado; senão, a tarefa.
        let note = |key: &str| {
            div()
                .debug_selector(|| "pomodoro-task".to_owned())
                .text_size(zoomed(cx, TEXT_CAPTION))
                .line_height(relative(1.45))
                .text_color(muted)
                .child(t(key))
                .into_any_element()
        };
        let task_line = match (can_log, task) {
            (false, _) => Some(note("pomodoro.no_vault")),
            (true, _) if !tasks => None,
            (true, None) => Some(note("pomodoro.no_task")),
            (true, Some(task)) => div()
                .debug_selector(|| "pomodoro-task".to_owned())
                .h_flex()
                .min_h(zoomed(cx, 22.))
                .gap(zoomed(cx, SPACE_2))
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(secondary)
                .child(Icon::new(IconName::ListChecks).size(zoomed(cx, 14.)))
                .child(div().flex_1().min_w_0().truncate().child(task))
                .child(
                    icon_button("pomodoro-unlink", IconName::X, 22., muted, cx)
                        .tooltip(t("pomodoro.unlink"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.drive(|timers, cx| timers.set_task(None, None, cx), cx)
                        })),
                )
                .into_any_element()
                .into(),
        };
        let main = match status {
            Status::Running => icon_text_button(
                "pomodoro-pause",
                IconName::Pause,
                t("pomodoro.button.pause"),
                true,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.drive(Timers::pause, cx))),
            Status::Idle | Status::Paused => icon_text_button(
                "pomodoro-start",
                IconName::Play,
                t(if idle {
                    "pomodoro.button.start"
                } else {
                    "pomodoro.button.resume"
                }),
                false,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.drive(Timers::start, cx))),
        };
        // Parado, não há fase para pular nem pomodoro para encerrar.
        let step = |id: &'static str, icon, tooltip: &str, cx: &App| {
            let color = if idle { theme.input } else { secondary };
            icon_button(id, icon, ICON_BUTTON, color, cx)
                .disabled(idle)
                .tooltip(t(tooltip))
        };
        let settings_open = self.settings_open;
        let gear = icon_button(
            "pomodoro-settings",
            IconName::Settings2,
            ICON_BUTTON,
            if settings_open {
                theme.foreground
            } else {
                muted
            },
            cx,
        )
        .when(settings_open, |gear| gear.bg(theme.accent))
        .tooltip(t("pomodoro.config"))
        .on_click(cx.listener(|this, _, _, cx| {
            this.settings_open = !this.settings_open;
            cx.notify();
        }));
        let buttons = div()
            .h_flex()
            .gap(zoomed(cx, SPACE_1P5))
            .child(main)
            .child(
                step("pomodoro-skip", IconName::SkipForward, "pomodoro.skip", cx)
                    .on_click(cx.listener(|this, _, _, cx| this.drive(Timers::skip, cx))),
            )
            .child(
                step("pomodoro-stop", IconName::Square, "pomodoro.stop", cx)
                    .on_click(cx.listener(|this, _, _, cx| this.drive(Timers::stop, cx))),
            )
            .child(div().flex_1())
            .child(gear);
        div()
            .v_flex()
            .debug_selector(|| "pomodoro-card".to_owned())
            .p(zoomed(cx, TIMER_CARD_PADDING))
            .gap(zoomed(cx, SPACE_2P5))
            .rounded(px(RADIUS_LG))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .child(head)
            .child(remaining)
            .child(progress_bar(fraction, running, cx))
            .children(task_line)
            .child(buttons)
            .when(settings_open, |card| card.child(self.render_settings(cx)))
    }

    /// As durações e o som, abertos pela engrenagem dentro do cartão.
    fn render_settings(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, secondary, foreground, border) = (
            theme.muted_foreground,
            theme.secondary_foreground,
            theme.foreground,
            theme.border,
        );
        let timers = self.timers.read(cx);
        let (config, sound) = (timers.pomodoro().config(), timers.sound());
        let rows = STEPS
            .into_iter()
            .enumerate()
            .map(|(index, (label, setting))| {
                let value = match setting {
                    Setting::Focus => config.focus_minutes,
                    Setting::ShortBreak => config.short_break_minutes,
                    Setting::LongBreak => config.long_break_minutes,
                    Setting::LongEvery => config.long_break_every,
                };
                let button = |side: usize, icon, delta: i32, cx: &mut Context<Self>| {
                    row_button(("pomodoro-step", index * 2 + side), icon, label, true, cx).on_click(
                        cx.listener(move |this, _, _, cx| this.adjust(setting, delta, cx)),
                    )
                };
                div()
                    .h_flex()
                    .h(zoomed(cx, TIMER_FIELD_ROW))
                    .gap(zoomed(cx, SPACE_1P5))
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(secondary)
                    .child(div().flex_1().child(t(label)))
                    .child(button(0, IconName::Minus, -1, cx))
                    .child(
                        div()
                            .w(zoomed(cx, TIMER_STEP_VALUE))
                            .text_center()
                            .text_color(foreground)
                            .child(value.to_string()),
                    )
                    .child(button(1, IconName::Plus, 1, cx))
                    .into_any_element()
            });
        let rows: Vec<AnyElement> = rows.collect();
        div()
            .v_flex()
            .gap(px(SPACE_0P5))
            .pt(zoomed(cx, SPACE_2P5))
            .border_t_1()
            .border_color(border)
            .child(
                div()
                    .mb(zoomed(cx, SPACE_1))
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .text_color(muted)
                    .child(t("pomodoro.config")),
            )
            .children(rows)
            .child(
                div()
                    .h_flex()
                    .h(zoomed(cx, TIMER_FIELD_ROW + 2.))
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(secondary)
                    .child(
                        Checkbox::new("pomodoro-sound")
                            .label(t("pomodoro.config.sound"))
                            .checked(sound)
                            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                let sound = *checked;
                                this.timers
                                    .update(cx, |timers, cx| timers.configure(config, sound, cx));
                            })),
                    ),
            )
    }

    /// O pomodoro numa linha, enquanto um alarme ocupa o topo: fase, tempo,
    /// pausar ou retomar e a seta que abre o cartão inteiro.
    pub(super) fn render_pomodoro_row(&self, cx: &mut Context<Self>) -> Div {
        let now = host::now(cx);
        let theme = cx.theme();
        let pomodoro = self.timers.read(cx).pomodoro();
        let status = pomodoro.status();
        let running = status == Status::Running;
        let (icon, tooltip) = if running {
            (IconName::Pause, "pomodoro.pause")
        } else {
            (IconName::Play, "pomodoro.start")
        };
        counter_row(IconName::Clock, running, cx)
            .debug_selector(|| "pomodoro-row".to_owned())
            .child(
                div()
                    .flex_1()
                    .text_color(theme.foreground)
                    .child(phase_name(pomodoro.phase())),
            )
            .child(
                div()
                    .text_color(theme.foreground)
                    .child(countdown_clock(pomodoro.remaining_seconds(&now))),
            )
            .child(
                row_button("pomodoro-row-toggle", icon, tooltip, true, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let act = if running {
                            Timers::pause
                        } else {
                            Timers::start
                        };
                        this.drive(act, cx)
                    },
                )),
            )
            .child(
                div().debug_selector(|| "pomodoro-expand".to_owned()).child(
                    row_button(
                        "pomodoro-expand",
                        IconName::ChevronDown,
                        "pomodoro.expand",
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pomodoro_open = true;
                        cx.notify();
                    })),
                ),
            )
    }
}

/// Quanto da fase já passou, de 0 a 1.
fn elapsed_fraction(pomodoro: &Pomodoro, now: &Zoned) -> f32 {
    let total = pomodoro.duration_seconds().max(1) as f32;
    (1.0 - pomodoro.remaining_seconds(now) as f32 / total).clamp(0.0, 1.0)
}

/// A barra de 4 px; só a que está contando ganha a cor de destaque.
fn progress_bar(fraction: f32, running: bool, cx: &App) -> Div {
    let theme = cx.theme();
    // O desenho pinta a parada em #4b4b53, entre `input` e o cinza do texto:
    // fica `input`, o token mais perto.
    let color = if running { theme.ring } else { theme.input };
    let radius = px(TIMER_PROGRESS / 2.);
    div()
        .h(zoomed(cx, TIMER_PROGRESS))
        .w_full()
        .rounded(radius)
        .bg(scriba_shell::theme::selected(cx))
        .child(
            div()
                .h_full()
                .w(relative(fraction))
                .rounded(radius)
                .bg(color),
        )
}
