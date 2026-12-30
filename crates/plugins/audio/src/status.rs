//! A gravação na barra de status: o que se grava, há quanto tempo, se o
//! microfone ouve, e os botões de pausar e parar.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::{
    RECORD_BUTTON, RECORD_DOT, RECORD_LEVEL_GAP, RECORD_LEVEL_HEIGHTS, RECORD_LEVEL_WIDTH,
    RECORD_NOTE_WIDTH, SPACE_2, STATUS_ICON,
};
use scriba_shell::views::host::{self, StatusItem};

use crate::labels;
use crate::service::{Live, Recording, Stage};

pub(crate) fn register(cx: &mut scriba_shell::plugins::Registrar) {
    host::register_status_item(
        cx,
        StatusItem {
            id: "recording",
            order: 5,
            render,
        },
    );
}

fn render(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let recording = Recording::shared(cx);
    let recording = recording.read(cx);
    match &recording.stage {
        Stage::Idle => None,
        Stage::Recording(live) => Some(live_item(live, cx)),
        Stage::Saving => Some(saving(cx)),
    }
}

fn item(selector: &'static str, cx: &App) -> Div {
    div()
        .debug_selector(move || selector.to_owned())
        .h_flex()
        .gap(zoomed(cx, SPACE_2))
}

fn saving(cx: &App) -> AnyElement {
    item("status-saving", cx)
        .child(Icon::new(IconName::Mic).size(zoomed(cx, STATUS_ICON)))
        .child(t("audio.saving"))
        .into_any_element()
}

fn live_item(live: &Live, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (selector, text, dot, pause_icon, pause_label) = if live.paused {
        (
            "status-recording-paused",
            "audio.paused_in",
            theme.muted_foreground,
            IconName::Play,
            "audio.resume_recording",
        )
    } else {
        (
            "status-recording",
            "audio.recording_in",
            theme.danger,
            IconName::Pause,
            "audio.pause_recording",
        )
    };
    let time = labels::clock_time(live.duration);
    let shown = format!("recording-time-{time}");
    item(selector, cx)
        .text_color(theme.foreground)
        .child(
            div()
                .flex_none()
                .size(zoomed(cx, RECORD_DOT))
                .rounded_full()
                .bg(dot),
        )
        // Um nome longo não empurra o tempo e os botões para fora da janela.
        .child(
            div()
                .max_w(zoomed(cx, RECORD_NOTE_WIDTH))
                .truncate()
                .child(tf(text, &[("note", &live.note)])),
        )
        .child(
            div()
                .flex_none()
                .debug_selector(move || shown.clone())
                .font_semibold()
                .font_features(labels::tabular())
                .child(time),
        )
        .when(!live.paused, |this| this.child(level(live.level, cx)))
        .child(
            button("recording-pause", pause_icon, pause_label, cx).on_click(|_, _, cx| {
                Recording::shared(cx).update(cx, |recording, cx| recording.toggle_pause(cx));
            }),
        )
        .child(
            button(
                "recording-stop",
                IconName::Square,
                "audio.stop_recording",
                cx,
            )
            .on_click(|_, _, cx| {
                Recording::shared(cx).update(cx, |recording, cx| recording.stop(cx))
            }),
        )
        .into_any_element()
}

/// Cinco barrinhas; as acesas mostram o quanto o microfone ouve.
fn level(level: u8, cx: &App) -> Div {
    let theme = cx.theme();
    let bars = RECORD_LEVEL_HEIGHTS.iter().enumerate().map(|(at, height)| {
        let lit = at < usize::from(level);
        div()
            .w(zoomed(cx, RECORD_LEVEL_WIDTH))
            .h(zoomed(cx, *height))
            .rounded(px(1.))
            .bg(if lit { theme.link } else { theme.input })
    });
    div()
        .debug_selector(move || format!("recording-level-{level}"))
        .flex()
        .flex_none()
        .items_end()
        .gap(zoomed(cx, RECORD_LEVEL_GAP))
        .children(bars)
}

fn button(id: &'static str, icon: IconName, label: &str, cx: &App) -> Button {
    Button::new(id)
        .ghost()
        .flex_none()
        .debug_selector(move || id.to_owned())
        .size(zoomed(cx, RECORD_BUTTON))
        .px_0()
        .accessibility_label(t(label))
        .tooltip(t(label))
        .child(
            Icon::new(icon)
                .size(zoomed(cx, STATUS_ICON))
                .text_color(cx.theme().foreground),
        )
}
