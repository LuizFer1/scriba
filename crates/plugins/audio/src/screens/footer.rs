//! O rodapé do tocador enquanto há uma transcrição do áudio: quanto falta, a
//! vez na fila, ou a decisão sobre o que já saiu.

use std::path::Path;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::{
    AUDIO_MIDDLE, PROGRESS_MIN, SPACE_1, SPACE_2, SPACE_3, TEXT_SMALL, TRANSCRIBE_BUTTON,
    TRANSCRIBE_FOOTER, TRANSCRIBE_FOOTER_ICON, TRANSCRIBE_FOOTER_Y,
};

use super::parts::{bar, once, small};
use super::texts;
use crate::labels::{audio_name, tabular};
use crate::transcribe::{Desk, Library, Queue, Stage, State, Ticket};

/// O que a barra mostra enquanto o modelo vai para a memória.
const LOADING: f32 = 0.02;

/// O que um botão do rodapé faz com o pedido.
type Act = fn(&mut Queue, &Path, &mut Context<Queue>);

struct Button {
    /// O nome nos testes.
    part: &'static str,
    label: &'static str,
    outline: bool,
    act: Act,
}

const CANCEL: Button = Button {
    part: "cancel",
    label: "dialog.cancel",
    outline: false,
    act: Queue::cancel,
};

const RETRY: Button = Button {
    part: "retry",
    label: "transcribe.retry",
    outline: true,
    act: Queue::retry,
};

const FETCH: Button = Button {
    part: "fetch",
    label: "transcribe.retry",
    outline: true,
    act: Queue::fetch,
};

const WITHOUT: Button = Button {
    part: "without",
    label: "transcribe.voices.skip",
    outline: false,
    act: Queue::go_without_voices,
};

const fn keep(outline: bool) -> Button {
    Button {
        part: "keep",
        label: "transcribe.keep",
        outline,
        act: Queue::keep,
    }
}

const DISCARD: Button = Button {
    part: "discard",
    label: "transcribe.discard",
    outline: false,
    // O que já parou sai da fila.
    act: Queue::cancel,
};

const COPY: Button = Button {
    part: "copy",
    label: "transcribe.copy",
    outline: true,
    act: Queue::copy,
};

struct Line {
    /// O estado no seletor dos testes.
    state: &'static str,
    text: SharedString,
    /// Com ela, uma barra entre o texto e os botões.
    fraction: Option<f32>,
    warning: bool,
    buttons: Vec<Button>,
}

impl Line {
    fn going(state: &'static str, text: SharedString, fraction: f32) -> Self {
        Self {
            state,
            text,
            fraction: Some(fraction),
            warning: false,
            buttons: vec![CANCEL],
        }
    }

    fn still(state: &'static str, text: SharedString, buttons: Vec<Button>) -> Self {
        Self {
            state,
            text,
            fraction: None,
            warning: false,
            buttons,
        }
    }

    fn warning(self) -> Self {
        Self {
            warning: true,
            ..self
        }
    }
}

/// O rodapé do tocador de `audio`; `None` se ele não está na fila. `target` o
/// distingue nos testes.
pub(crate) fn footer(audio: &Path, target: &str, cx: &App) -> Option<Div> {
    let desk = Desk::opened(cx)?;
    let queue = desk.queue.read(cx);
    let ticket = queue.of(audio)?;
    let line = line(ticket, queue, desk.library.read(cx));
    Some(draw(line, &desk.queue, audio, target, cx))
}

fn line(ticket: &Ticket, queue: &Queue, library: &Library) -> Line {
    match &ticket.stage {
        Stage::Waiting => waiting(ticket, queue, library),
        Stage::Separating => {
            let percent = ticket.percent();
            let text = tf(
                "transcribe.separating",
                &[("percent", &format!("{percent}%"))],
            );
            Line::going("separating", text, f32::from(percent) / 100.)
        }
        Stage::Loading => Line::going("loading", t("transcribe.loading"), LOADING),
        Stage::Hearing => {
            let percent = ticket.percent();
            let text = tf("transcribe.hearing", &[("percent", &format!("{percent}%"))]);
            Line::going("hearing", text, f32::from(percent) / 100.)
        }
        Stage::Stopped(None) => {
            let text = texts::until("transcribe.cancelled", ticket);
            Line::still("cancelled", text, vec![keep(true), DISCARD])
        }
        Stage::Stopped(Some(_)) => {
            let (state, last) = match ticket.text.is_empty() {
                true => ("failed", DISCARD),
                false => ("stopped", keep(false)),
            };
            Line::still(state, texts::stopped(ticket), vec![RETRY, last]).warning()
        }
        Stage::Refused => {
            let text = t("transcribe.refused");
            Line::still("refused", text, vec![COPY, DISCARD]).warning()
        }
    }
}

/// O que falta para a vez dele: o modelo chegar, ou os outros acabarem.
fn waiting(ticket: &Ticket, queue: &Queue, library: &Library) -> Line {
    let Some(model) = ticket.missing(library) else {
        return match queue.before(&ticket.request.audio, library) {
            Some(before) => {
                let name = audio_name(&before.request.file);
                let text = tf("transcribe.queued", &[("name", &name)]);
                Line::still("queued", text, vec![CANCEL])
            }
            None => Line::going("loading", t("transcribe.loading"), LOADING),
        };
    };
    let name = texts::of("name", model);
    // Sem as vozes ainda dá para transcrever.
    let other = match library.voices == model {
        true => WITHOUT,
        false => CANCEL,
    };
    match library.state(model) {
        State::Ready => Line::going("loading", t("transcribe.loading"), LOADING),
        State::Downloading { received } => {
            let part = texts::fraction(received, model);
            let args = [("name", name.as_str()), ("percent", &texts::percent(part))];
            Line::going("downloading", tf("transcribe.downloading", &args), part)
        }
        State::Checking => Line::going("checking", t("transcribe.checking"), 1.),
        State::Missing { .. } => {
            let text = tf("transcribe.missing", &[("name", &name)]);
            let fetch = Button {
                label: "transcribe.download.short",
                ..FETCH
            };
            Line::still("missing", text, vec![fetch, other])
        }
        State::Failed(error) => {
            let text = texts::problem(error, model, library);
            Line::still("no-model", text, vec![FETCH, other]).warning()
        }
    }
}

fn draw(line: Line, queue: &Entity<Queue>, audio: &Path, target: &str, cx: &App) -> Div {
    let theme = cx.theme();
    let buttons = line.buttons.into_iter().map(|button| {
        let selector = format!("transcribe-{}-{target}", button.part);
        let (queue, audio, act) = (queue.clone(), audio.to_owned(), button.act);
        let size = (TRANSCRIBE_BUTTON, TEXT_SMALL);
        small(selector, t(button.label), None, size, button.outline, cx).on_click(once(
            move |_, cx| {
                queue.update(cx, |queue, cx| act(queue, &audio, cx));
            },
        ))
    });
    let state = format!("transcribe-{}-{target}", line.state);
    let shown = format!("transcribe-text-{}", line.text);
    let moving = line.fraction.is_some();
    let mut room = AUDIO_MIDDLE;
    let icon = line.warning.then(|| {
        room += TRANSCRIBE_FOOTER_ICON + SPACE_3;
        Icon::new(IconName::TriangleAlert)
            .flex_none()
            .size(zoomed(cx, TRANSCRIBE_FOOTER_ICON))
            .text_color(theme.warning)
    });
    div()
        .debug_selector(move || state)
        .flex()
        // Numa coluna estreita os botões descem.
        .flex_wrap()
        .items_center()
        .w_full()
        .min_h(zoomed(cx, TRANSCRIBE_FOOTER))
        .gap_x(zoomed(cx, SPACE_3))
        .gap_y(zoomed(cx, SPACE_1))
        .px(zoomed(cx, SPACE_3))
        .py(zoomed(cx, TRANSCRIBE_FOOTER_Y))
        .border_t_1()
        .border_color(theme.border)
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(theme.secondary_foreground)
        .child(
            div()
                .debug_selector(move || shown)
                .flex()
                .items_center()
                .gap(zoomed(cx, SPACE_3))
                .font_features(tabular())
                .when(!moving, |this| {
                    this.flex_1().flex_basis(zoomed(cx, room)).min_w_0()
                })
                .children(icon)
                .child(div().min_w_0().child(line.text)),
        )
        .children(line.fraction.map(|fraction| {
            div()
                .flex_1()
                .min_w(zoomed(cx, PROGRESS_MIN))
                .child(bar(fraction, cx))
        }))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(zoomed(cx, SPACE_2))
                .children(buttons),
        )
}
