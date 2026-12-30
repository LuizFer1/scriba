//! A primeira reunião pergunta se é para separar quem fala. A resposta fica, e
//! muda nas configurações.

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _};
use gpui_kit::*;
use scriba_shell::app;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Question;
use scriba_shell::ui::question::{self, button};

use super::parts::cancel;
use super::texts;
use crate::flac::is_meeting;
use crate::transcribe::{Desk, Model, Request, separate};

/// Põe `request` na fila, separando quem fala se for uma reunião e a pessoa
/// quiser.
pub(super) fn push(
    desk: &Desk,
    request: Request,
    model: &'static Model,
    window: &mut Window,
    cx: &mut App,
) {
    let meeting = is_meeting(&request.audio);
    let queue = desk.queue.clone();
    let push = move |split: bool, cx: &mut App| {
        let request = request.clone();
        queue.update(cx, |queue, cx| queue.push(request, model, split, cx));
    };
    match app::settings(cx).audio.transcription.separate {
        _ if !meeting => push(false, cx),
        Some(split) => push(split, cx),
        None => ask(desk.library.read(cx).voices, push, window, cx),
    }
}

fn ask(
    voices: &Model,
    push: impl Fn(bool, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let size = texts::size(voices.bytes);
    let question = Question {
        title: t("transcribe.voices.title"),
        text: tf("transcribe.voices.text", &[("size", &size)]),
        ok: t("transcribe.voices.ok"),
        strong: None,
        other: None,
    };
    let answer = move |split: bool, cx: &mut App| {
        separate(split, cx);
        push(split, cx);
    };
    let clicked = answer.clone();
    let buttons = move |cx: &App| {
        let reply = |id, label: &str, split: bool| {
            let answer = clicked.clone();
            button(id, t(label), cx).on_click(move |_, window, cx| {
                window.close_dialog(cx);
                answer(split, cx);
            })
        };
        let (without, ok) = ("transcribe-voices-without", "transcribe-voices-ok");
        let plain = reply(without, "transcribe.voices.without", false)
            .outline()
            .bg(cx.theme().popover);
        let split = reply(ok, "transcribe.voices.ok", true)
            .primary()
            .font_semibold();
        vec![
            cancel("transcribe-voices-cancel", cx),
            (without, plain),
            (ok, split),
        ]
    };
    let on_ok = move |_: &mut Window, cx: &mut App| {
        answer(true, cx);
        true
    };
    question::ask("transcribe-voices", question, buttons, on_ok, window, cx);
}
