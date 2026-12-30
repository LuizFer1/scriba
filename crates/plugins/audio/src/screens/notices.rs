//! Os avisos do fim de uma transcrição. Com a nota à vista, o texto que entrou
//! já é o aviso.

use gpui_kit::assets::IconName;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Theme, WindowExt as _};
use gpui_kit::*;
use scriba_shell::i18n::{t, tf, tn};
use scriba_shell::ui::notice::{card, card_button};
use scriba_shell::workspace::Attached;
use scriba_shell::workspace::fs::FsError;

use super::names::ask_names;
use super::texts;
use crate::labels::{audio_name, spelled, time};
use crate::transcribe::{Desk, Outcome, Request, Ticket};

/// Avisa, na janela em que se pediu, como `ticket` acabou.
pub fn tell(ticket: &Ticket, outcome: Outcome, cx: &mut App) {
    let request = &ticket.request;
    let workspace = request.workspace.clone();
    let placed_text = matches!(outcome, Outcome::Placed(_));
    let _ = request.window.update(cx, |_, window, cx| {
        let active = workspace.read_with(cx, |workspace, _| workspace.active_path());
        let active = active.ok().flatten();
        if placed_text && ticket.unseparated {
            window.push_notification(unseparated(cx), cx);
        }
        let notice = match outcome {
            Outcome::Placed(attached) if active.as_ref() == Some(&attached.note) => {
                if ticket.voices == 0 {
                    return;
                }
                separated(ticket, cx)
            }
            Outcome::Placed(attached) => placed(ticket, attached, cx),
            Outcome::Silent => silent(ticket, cx),
            Outcome::Refused(error) => refused(ticket, &error, cx),
            Outcome::Stopped if active.as_ref() == Some(&request.note) => return,
            Outcome::Stopped => stopped(ticket, cx),
        };
        window.push_notification(notice, cx);
    });
}

fn placed(ticket: &Ticket, attached: Attached, cx: &App) -> Notification {
    let note = [("note", attached.note.stem())];
    let (title, text) = if ticket.is_partial() {
        let args = [("heard", time(ticket.heard)), ("total", time(ticket.total))];
        let args = args.each_ref().map(|(name, value)| (*name, value.as_str()));
        (
            tf("transcribe.partial.title", &note),
            tf("transcribe.partial.text", &args),
        )
    } else {
        let length = spelled(ticket.total);
        (
            tf("transcribe.done.title", &note),
            done_text(ticket, &length),
        )
    };
    let notice = plain("transcribe-done", title, text, cx);
    with_show(notice, "show-transcription", ticket)
}

/// `32 min 10 s de áudio · 3 participantes`.
fn done_text(ticket: &Ticket, length: &str) -> SharedString {
    let text = tf("transcribe.done.text", &[("time", length)]);
    if ticket.voices == 0 {
        return text;
    }
    let people = tn("transcribe.participants", ticket.voices.into());
    format!("{text} · {people}").into()
}

/// As vozes já têm número, e podem ter nome.
fn separated(ticket: &Ticket, cx: &App) -> Notification {
    let title = tn("transcribe.voices.done", ticket.voices.into());
    let selector = "transcribe-voices-done";
    let text = t("transcribe.voices.done.text");
    let color = |theme: &Theme| theme.secondary_foreground;
    let request = ticket.request.clone();
    let notice = card(selector, IconName::Users, color, title, text, cx);
    notice.pr_0().action(move |_, _, cx| {
        let request = request.clone();
        card_button("name-speakers", t("transcribe.voices.name"), cx).on_click(cx.listener(
            move |notification, _, window, cx| {
                notification.dismiss(window, cx);
                let request = request.clone();
                window.defer(cx, move |window, cx| ask_names(request, window, cx));
            },
        ))
    })
}

fn unseparated(cx: &App) -> Notification {
    let title = t("transcribe.voices.failed");
    let text = t("transcribe.voices.failed.text");
    warning("transcribe-unseparated", title, text, cx)
}

/// O botão "Ver na nota", que leva ao tocador; `id` o nomeia nos testes.
fn with_show(notice: Notification, id: &'static str, ticket: &Ticket) -> Notification {
    let (request, number) = (ticket.request.clone(), ticket.id);
    notice.pr_0().action(move |_, _, cx| {
        let request = request.clone();
        card_button(id, t("audio.show_in_note"), cx).on_click(cx.listener(
            move |notification, _, window, cx| {
                notification.dismiss(window, cx);
                let request = still(number, cx).unwrap_or_else(|| request.clone());
                let _ = request.workspace.update(cx, |workspace, cx| {
                    workspace.show_embed(&request.place(), &request.file, window, cx);
                });
            },
        ))
    })
}

/// O pedido `number`, se ainda espera a pessoa, com os caminhos de agora.
fn still(number: u64, cx: &App) -> Option<Request> {
    let desk = Desk::opened(cx)?;
    desk.queue.read(cx).request(number).cloned()
}

fn silent(ticket: &Ticket, cx: &App) -> Notification {
    let name = audio_name(&ticket.request.file);
    let text = tf("transcribe.silent.text", &[("name", &name)]);
    plain("transcribe-silent", t("transcribe.silent.title"), text, cx)
}

fn plain(
    selector: &'static str,
    title: SharedString,
    text: SharedString,
    cx: &App,
) -> Notification {
    let color = |theme: &Theme| theme.secondary_foreground;
    card(selector, IconName::Captions, color, title, text, cx)
}

/// Um aviso que espera a pessoa.
fn warning(
    selector: &'static str,
    title: SharedString,
    text: SharedString,
    cx: &App,
) -> Notification {
    let icon = IconName::TriangleAlert;
    let warning = card(selector, icon, |theme| theme.warning, title, text, cx);
    warning.autohide(false).pr_0()
}

/// O que fazer com ela está no rodapé do tocador.
fn stopped(ticket: &Ticket, cx: &App) -> Notification {
    let name = audio_name(&ticket.request.file);
    let title = tf("transcribe.halted.title", &[("name", &name)]);
    let notice = warning("transcribe-halted", title, texts::stopped(ticket), cx);
    with_show(notice, "show-halted", ticket)
}

/// O texto que a nota não recebeu.
fn refused(ticket: &Ticket, error: &FsError, cx: &App) -> Notification {
    let request = &ticket.request;
    let title = t("transcribe.refused.title");
    let (selector, title, text) = match error {
        FsError::NotFound if !request.has_note() => (
            "transcribe-no-note",
            t("transcribe.no_note.title"),
            t("transcribe.no_note.text"),
        ),
        FsError::NotFound => {
            let name = audio_name(&request.file);
            let args = [("name", name.as_str()), ("note", request.note.stem())];
            let text = tf("transcribe.refused.gone", &args);
            ("transcribe-refused", title, text)
        }
        _ => ("transcribe-refused", title, t("transcribe.refused.other")),
    };
    let notice = warning(selector, title, text, cx);
    let (number, text) = (ticket.id, ticket.text.clone());
    notice.action(move |_, _, cx| {
        let text = text.clone();
        card_button("copy-transcription", t("transcribe.copy"), cx).on_click(cx.listener(
            move |notification, _, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                if let Some(request) = still(number, cx)
                    && let Some(desk) = Desk::opened(cx)
                {
                    let audio = &request.audio;
                    desk.queue.update(cx, |queue, cx| queue.copy(audio, cx));
                }
                notification.dismiss(window, cx);
            },
        ))
    })
}
