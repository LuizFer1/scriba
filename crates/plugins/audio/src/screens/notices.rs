//! Os avisos do fim de uma transcrição. Com a nota à vista, o texto que entrou
//! já é o aviso.

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_shell::i18n::{t, tf};
use scriba_shell::ui::notice::{card, card_button};
use scriba_shell::workspace::Attached;
use scriba_shell::workspace::fs::FsError;

use crate::labels::{audio_name, spelled, time};
use crate::notices::{Shown, with_show};
use crate::transcribe::{Outcome, Ticket};

/// Avisa, na janela em que se pediu, como `ticket` acabou.
pub fn tell(ticket: &Ticket, outcome: Outcome, cx: &mut App) {
    let request = &ticket.request;
    let workspace = request.workspace.clone();
    let _ = request.window.update(cx, |_, window, cx| {
        let notice = match outcome {
            Outcome::Placed(attached) => {
                let active = workspace.read_with(cx, |workspace, _| workspace.active_path());
                if active.ok().flatten().as_ref() == Some(&attached.note) {
                    return;
                }
                placed(ticket, attached, cx)
            }
            Outcome::Silent => silent(ticket, cx),
            Outcome::Refused(error, text) => refused(&error, text, cx),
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
            tf("transcribe.done.text", &[("time", &length)]),
        )
    };
    let notice = plain("transcribe-done", title, text, cx);
    let request = &ticket.request;
    let shown = Shown {
        workspace: request.workspace.clone(),
        vault: request.vault.clone(),
        mode: request.mode,
        attached,
    };
    with_show(notice, "show-transcription", shown)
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
    let icon = IconName::Captions;
    card(
        selector,
        icon,
        |theme| theme.secondary_foreground,
        title,
        text,
        cx,
    )
}

/// O texto que não coube na nota só existe aqui: o aviso espera a pessoa.
fn refused(error: &FsError, text: String, cx: &App) -> Notification {
    let title = match error {
        FsError::NotFound => "transcribe.refused.gone",
        _ => "transcribe.refused.other",
    };
    let warning = card(
        "transcribe-refused",
        IconName::TriangleAlert,
        |theme| theme.warning,
        t(title),
        t("transcribe.refused.text"),
        cx,
    );
    warning.autohide(false).pr_0().action(move |_, _, cx| {
        let text = text.clone();
        card_button("copy-transcription", t("transcribe.copy"), cx).on_click(cx.listener(
            move |notification, _, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                notification.dismiss(window, cx);
            },
        ))
    })
}
