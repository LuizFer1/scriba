//! Painel compacto de pomodoro, contagens, cronômetro e alarmes, e o diálogo
//! de um alarme novo. O que pede atenção (um alarme tocando) sobe para o topo
//! e o pomodoro recolhe numa linha no fim.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, StyledExt as _};
use gpui_kit::*;
use scriba_features::time::pomodoro::PomodoroConfig;

use super::alarms::Alarms;
use super::host::{self, StatusItem};
use super::timers::{self, Alert, Timers, announce};
use super::tray::toggle_pomodoro;
use super::{indicators, vault_scan};
use crate::app::zoomed;
use crate::commands::shell::Handler;
use crate::commands::{Command, CommandRegistry};
use crate::i18n::t;
use crate::theme::metrics::{
    CANVAS_LINE_HEIGHT, RADIUS_MD, SPACE_1P5, SPACE_2, SPACE_2P5, TEXT_BODY, TEXT_CAPTION,
    TIMER_BUTTON, TIMER_ROW, TIMER_SECTION, TIMER_SMALL_BUTTON,
};
use crate::ui::notice::notice;
use crate::workspace::panels::{PanelContext, Placement, ViewSpec, register_view};

mod alarms;
mod counters;
mod new_alarm;
mod pomodoro;
mod task_actions;

pub use new_alarm::new_alarm_dialog;

pub const TIMERS_VIEW: &str = "pomodoro";

/// A vista e os indicadores de pomodoro, contagem e alarmes.
pub(super) fn register(cx: &mut App) {
    register_view(
        cx,
        ViewSpec {
            id: TIMERS_VIEW,
            title_key: "pomodoro.title",
            icon: IconName::Timer,
            placement: Placement::Right,
            rail: true,
            build: |context, window, cx| cx.new(|cx| TimersPanel::new(context, window, cx)).into(),
        },
    );
    for (id, render) in [
        (
            "pomodoro",
            indicators::pomodoro_indicator as fn(&mut Window, &mut App) -> Option<AnyElement>,
        ),
        ("countdown", indicators::countdown_indicator),
        ("alarms", indicators::alarm_indicator),
    ] {
        host::register_status_item(cx, StatusItem { id, render });
    }
    task_actions::register(cx);
}

pub(super) fn register_commands(registry: &mut CommandRegistry<Handler>) {
    registry.register(Command {
        id: "pomodoro.open",
        title_key: "pomodoro.cmd.open",
        default_keys: &[],
        run: |workspace, window, cx| workspace.open_view(TIMERS_VIEW, window, cx),
    });
    registry.register(Command {
        id: "pomodoro.toggle",
        title_key: "pomodoro.cmd.toggle",
        default_keys: &[],
        run: |_, _, cx| cx.defer(toggle_pomodoro),
    });
    registry.register(Command {
        id: "alarm.new",
        title_key: "alarm.cmd.new",
        default_keys: &[],
        run: |_, window, cx| new_alarm_dialog(String::new(), None, window, cx),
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
    timers: Entity<Timers>,
    alarms: Entity<Alarms>,
    minutes: Entity<InputState>,
    label: Entity<InputState>,
    settings_open: bool,
    /// O pomodoro inteiro, aberto pela seta enquanto um alarme o recolhe.
    pomodoro_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl TimersPanel {
    pub fn new(_: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let timers = timers::shared(cx);
        let alarms = super::alarms::shared(cx);
        let minutes =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("pomodoro.countdown.minutes")));
        let label =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("pomodoro.countdown.label")));
        let subscriptions = vec![
            cx.observe(&timers, |_, _, cx| cx.notify()),
            cx.observe(&alarms, |_, _, cx| cx.notify()),
            cx.observe(&vault_scan::shared(cx), |_, _, cx| cx.notify()),
        ];
        Self {
            timers,
            alarms,
            minutes,
            label,
            settings_open: false,
            pomodoro_open: false,
            _subscriptions: subscriptions,
        }
    }

    fn drive(
        &mut self,
        act: impl FnOnce(&mut Timers, &mut Context<Timers>) -> Option<Alert>,
        cx: &mut Context<Self>,
    ) {
        let alert = self.timers.update(cx, act);
        announce(alert.into_iter().collect(), cx);
    }

    fn adjust(&mut self, setting: Setting, delta: i32, cx: &mut Context<Self>) {
        let timers = self.timers.read(cx);
        let mut config: PomodoroConfig = timers.pomodoro().config();
        let sound = timers.sound();
        let value = match setting {
            Setting::Focus => &mut config.focus_minutes,
            Setting::ShortBreak => &mut config.short_break_minutes,
            Setting::LongBreak => &mut config.long_break_minutes,
            Setting::LongEvery => &mut config.long_break_every,
        };
        *value = value.saturating_add_signed(delta);
        self.timers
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
        self.timers.update(cx, |timers, cx| {
            timers.add_countdown(minutes * 60, label, cx);
        });
        for input in [&self.minutes, &self.label] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }
}

/// O título de uma seção, cinza de 12 px, com um resumo à direita.
fn section(title: &str, aside: Option<SharedString>, cx: &App) -> Div {
    div()
        .h_flex()
        .min_h(zoomed(cx, TIMER_SECTION))
        .pt(zoomed(cx, 14.))
        .pb(zoomed(cx, SPACE_1P5))
        .px(zoomed(cx, SPACE_1P5))
        .gap(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, TEXT_CAPTION))
        .text_color(cx.theme().muted_foreground)
        .child(div().flex_1().child(t(title)))
        .children(aside)
}

/// Um botão de texto de `height` px: cheio no destaque (o que conta agora) ou
/// com contorno. Também o do aviso de alarme.
pub(crate) fn text_button(
    id: impl Into<ElementId>,
    label: SharedString,
    primary: bool,
    height: f32,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    let text = if height < TIMER_BUTTON {
        TEXT_BODY - 1.
    } else {
        TEXT_BODY
    };
    let button = Button::new(id)
        .h(zoomed(cx, height))
        .px(zoomed(cx, 14.))
        .gap(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, text))
        .child(label);
    if primary {
        button.primary().font_semibold()
    } else {
        button
            .outline()
            .bg(theme.popover)
            .border_color(theme.input)
            .text_color(theme.foreground)
    }
}

/// `text_button` de 30 px com o ícone antes do rótulo.
fn icon_text_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: SharedString,
    primary: bool,
    cx: &App,
) -> Button {
    text_button(id, label, primary, TIMER_BUTTON, cx).icon(Icon::new(icon).size(zoomed(cx, 14.)))
}

/// Botão quadrado só com ícone, de `size` px, na cor `color`.
fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    size: f32,
    color: Hsla,
    cx: &App,
) -> Button {
    Button::new(id)
        .ghost()
        .size(zoomed(cx, size))
        .px_0()
        .text_color(color)
        .child(Icon::new(icon).size(zoomed(cx, 14.)))
}

/// Os botões de 24 px das linhas, cinza; `enabled` falso os apaga.
fn row_button(
    id: impl Into<ElementId>,
    icon: IconName,
    tooltip: &str,
    enabled: bool,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    let color = if enabled {
        theme.muted_foreground
    } else {
        theme.input
    };
    icon_button(id, icon, TIMER_SMALL_BUTTON, color, cx)
        .disabled(!enabled)
        .tooltip(t(tooltip))
}

/// Uma linha de 36 px em fundo de superfície: contagem, cronômetro ou o
/// pomodoro recolhido. Os botões vêm como filhos.
fn counter_row(icon: IconName, active: bool, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .h_flex()
        .h(zoomed(cx, TIMER_ROW))
        .pl(zoomed(cx, SPACE_2))
        .pr(px(4.))
        .gap(zoomed(cx, SPACE_2))
        .rounded(px(RADIUS_MD))
        .bg(theme.popover)
        .text_size(zoomed(cx, TEXT_BODY))
        .child(Icon::new(icon).size(zoomed(cx, 14.)).text_color(if active {
            theme.link
        } else {
            theme.secondary_foreground
        }))
}

/// "em pausa", em cinza, ao lado do tempo parado.
fn paused_tag(cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_CAPTION))
        .text_color(cx.theme().muted_foreground)
        .child(t("pomodoro.paused"))
}

/// Um campo de 30 px do painel.
fn small_field(state: &Entity<InputState>, cx: &App) -> Input {
    // `Input::h` só vale para várias linhas; a altura da caixa é a do estilo.
    Styled::h(Input::new(state), zoomed(cx, TIMER_BUTTON))
        .px(zoomed(cx, SPACE_2P5))
        .text_size(zoomed(cx, TEXT_BODY))
        .bg(cx.theme().popover)
}

impl Render for TimersPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx);
        let attention = !self.alarms.read(cx).pending(&now).is_empty();
        // O próximo alarme recolhe o pomodoro de novo.
        self.pomodoro_open &= attention;
        let pomodoro = if attention && !self.pomodoro_open {
            self.render_pomodoro_row(cx).into_any_element()
        } else {
            self.render_pomodoro(cx).into_any_element()
        };
        let pomodoro = div()
            .v_flex()
            .child(self.pomodoro_section(cx))
            .child(pomodoro)
            .into_any_element();
        let alarms = self.render_alarms(cx).into_any_element();
        let counters = [
            self.render_countdowns(cx).into_any_element(),
            self.render_stopwatch(cx).into_any_element(),
        ];
        let (first, last) = if attention {
            (alarms, pomodoro)
        } else {
            (pomodoro, alarms)
        };
        div()
            .id("timers")
            .v_flex()
            .size_full()
            .overflow_y_scroll()
            .px(zoomed(cx, SPACE_2P5))
            .pb(zoomed(cx, SPACE_2P5))
            .line_height(relative(CANVAS_LINE_HEIGHT))
            .text_size(zoomed(cx, TEXT_BODY))
            .child(first)
            .children(counters)
            .child(last)
    }
}
