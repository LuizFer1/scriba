//! Os avisos de uma gravação: onde ela entrou, ou por que não deu.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_shell::i18n::{file_size, t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::ui::notice::{card, card_button, done};
use scriba_shell::views::host;

use crate::input::InputError;
use crate::labels;
use crate::recorder::{Missing, RecordError};
use crate::service::{End, Recording, Saved, Take};

pub(crate) fn fail(key: &str, window: &mut Window, cx: &mut App) {
    window.push_notification(Notification::error(t(key)).title(t("error.title")), cx);
}

/// O aviso do que falta do som do computador na reunião em andamento, um por
/// vez.
struct LiveNotice;

/// A etiqueta dele no sistema.
const LIVE: &str = "audio:computer";
/// A do aviso de que a gravação parou sozinha.
const STOPPED: &str = "audio:stopped";
const HEAR_ALL: &str = "hear-all-outputs";

pub(crate) fn register(cx: &mut Registrar) {
    host::register_notice_click(cx, &[LIVE, STOPPED], clicked);
}

/// Avisa o que falta do som do computador, também fora do Scriba, porque quem
/// está na reunião está em outra janela; `None` tira o aviso. Com `all`, já se
/// ouvem todas as saídas, e não há o que oferecer.
pub(crate) fn computer(missing: Option<Missing>, all: bool, window: &mut Window, cx: &mut App) {
    let Some(missing) = missing else {
        return clear_live(window, cx);
    };
    let (title, text) = match (missing, all) {
        (Missing::Lost, false) => ("audio.output.lost.title", "audio.output.lost.text"),
        (Missing::Lost, true) => ("audio.output.lost.title", "audio.output.lost.all"),
        (_, false) => ("audio.output.quiet.title", "audio.output.quiet.text"),
        (_, true) => ("audio.output.quiet.title", "audio.output.quiet.all"),
    };
    let mut notice = computer_notice(title, text, cx)
        .id::<LiveNotice>()
        .autohide(false);
    let mut actions = Vec::new();
    if !all {
        let label = t("audio.output.hear_all");
        actions.push(SystemNotificationAction {
            id: HEAR_ALL.into(),
            label: label.clone(),
        });
        notice = notice.pr_0().action(move |_, _, cx| {
            // Depois do clique: dentro dele o aviso ainda está em uso.
            card_button(HEAR_ALL, label.clone(), cx)
                .on_click(|_, window, cx| window.defer(cx, hear_all))
        });
    }
    window.push_notification(notice, cx);
    cx.show_system_notification(SystemNotification {
        tag: LIVE.into(),
        title: t(title),
        body: t(text),
        actions,
    });
}

pub(crate) fn clear_live(window: &mut Window, cx: &mut App) {
    window.remove_notification::<LiveNotice>(cx);
    cx.dismiss_system_notification(LIVE).detach();
}

fn hear_all(window: &mut Window, cx: &mut App) {
    clear_live(window, cx);
    if Recording::shared(cx).update(cx, |recording, _| recording.hear_all()) {
        done(window, cx, "audio.output.hearing_all");
    }
}

/// O clique na notificação do sistema: o botão age sem trazer o Scriba.
fn clicked(response: SystemNotificationResponse, cx: &mut App) {
    if response.action_id.as_deref() == Some(HEAR_ALL) {
        host::with_workspace(cx, |_, window, cx| hear_all(window, cx));
    } else {
        host::show_main_window(cx);
    }
}

/// Os avisos do fim de uma gravação.
pub(crate) fn tell(
    take: &Take,
    saved: Result<Option<Saved>, ()>,
    end: &End,
    window: &mut Window,
    cx: &mut App,
) {
    let lost = end.failure == Some(RecordError::Input(InputError::Lost));
    let entered = matches!(saved, Ok(Some(_)));
    if end.failure.is_some() {
        tell_stopped(lost, &saved, cx);
    }
    if let Some(failure) = &end.failure
        && !(lost && entered)
    {
        tell_problem(failure, window, cx);
    }
    let saved = match saved {
        Ok(Some(saved)) => saved,
        Ok(None) => return,
        Err(()) => return fail("audio.error.save", window, cx),
    };
    // O que se ouviu entrou: um aviso só diz isso e o que faltou.
    if lost {
        tell_lost(take, &saved, window, cx);
    }
    if end.silent {
        tell_silent(take, &saved, window, cx);
    }
    if !lost && !end.silent {
        tell_saved(take, &saved, window, cx);
    }
}

/// O aviso de um problema com o microfone ou com o som do computador.
#[derive(Debug, PartialEq, Eq)]
struct Warning {
    title: &'static str,
    text: &'static str,
    /// Se leva o botão "Abrir configurações": só o Windows tem a página.
    settings: bool,
}

/// `None` se a falha não é de nenhum dos dois.
fn warning_of(failure: &RecordError, windows: bool) -> Option<Warning> {
    let error = match failure {
        RecordError::Input(error) => error,
        RecordError::Computer(error) => return Some(computer_warning(error)),
        RecordError::Disk(_) => return None,
    };
    let (title, text, settings) = match error {
        InputError::Unplugged => ("audio.unplugged.title", "audio.unplugged.text", false),
        InputError::NoDevice | InputError::Lost => (
            "audio.no_microphone.title",
            "audio.no_microphone.text",
            false,
        ),
        InputError::Denied if windows => ("audio.denied.title", "audio.denied.text", true),
        InputError::Denied => ("audio.denied.title_linux", "audio.denied.text_linux", false),
        InputError::Other(_) => return None,
    };
    Some(Warning {
        title,
        text,
        settings,
    })
}

fn computer_warning(error: &InputError) -> Warning {
    let (title, text) = match error {
        InputError::Unplugged => (
            "audio.output.unplugged.title",
            "audio.output.unplugged.text",
        ),
        InputError::NoDevice | InputError::Lost => {
            ("audio.output.none.title", "audio.output.none.text")
        }
        InputError::Denied | InputError::Other(_) => {
            ("audio.output.failed.title", "audio.output.failed.text")
        }
    };
    Warning {
        title,
        text,
        settings: false,
    }
}

fn tell_problem(failure: &RecordError, window: &mut Window, cx: &mut App) {
    let Some(problem) = warning_of(failure, cfg!(windows)) else {
        fail("audio.error.record", window, cx);
        return;
    };
    let mut notice = match failure {
        RecordError::Computer(_) => computer_notice(problem.title, problem.text, cx),
        _ => warning(problem.title, t(problem.text), cx),
    };
    if problem.settings {
        notice = notice.pr_0().action(|_, _, cx| {
            card_button("open-microphone-settings", t("audio.open_settings"), cx).on_click(
                cx.listener(|notification, _, window, cx| {
                    notification.dismiss(window, cx);
                    cx.open_url("ms-settings:privacy-microphone");
                }),
            )
        });
    }
    window.push_notification(notice, cx);
}

fn warning(title: &str, text: SharedString, cx: &App) -> Notification {
    card(
        "audio-warning",
        IconName::MicOff,
        |theme| theme.warning,
        t(title),
        text,
        cx,
    )
}

/// Um aviso sobre o som do computador.
fn computer_notice(title: &str, text: &str, cx: &App) -> Notification {
    card(
        "audio-computer-warning",
        IconName::VolumeOff,
        |theme| theme.warning,
        t(title),
        t(text),
        cx,
    )
}

fn tell_silent(take: &Take, saved: &Saved, window: &mut Window, cx: &mut App) {
    let notice = computer_notice("audio.output.silent.title", "audio.output.silent.text", cx);
    window.push_notification(with_show(notice, take, saved), cx);
}

/// Diz fora do Scriba que a gravação parou no meio: quem grava pode estar em
/// outra janela. Se ela nem começou, quem a pediu está olhando.
fn tell_stopped(lost: bool, saved: &Result<Option<Saved>, ()>, cx: &mut App) {
    let title = if lost {
        "audio.lost.title"
    } else {
        "audio.error.record"
    };
    let body = match saved {
        Ok(Some(saved)) => entered_text(saved),
        Ok(None) => return,
        Err(()) => t("audio.error.save"),
    };
    cx.show_system_notification(SystemNotification {
        tag: STOPPED.into(),
        title: t(title),
        body,
        actions: Vec::new(),
    });
}

fn entered_text(saved: &Saved) -> SharedString {
    let length = labels::spelled(saved.duration);
    tf("audio.lost.text", &[("time", &length)])
}

fn tell_lost(take: &Take, saved: &Saved, window: &mut Window, cx: &mut App) {
    let notice = warning("audio.lost.title", entered_text(saved), cx);
    window.push_notification(with_show(notice, take, saved), cx);
}

fn tell_saved(take: &Take, saved: &Saved, window: &mut Window, cx: &mut App) {
    let title = tf("audio.saved_in", &[("note", saved.attached.note.stem())]);
    let text = summary(saved.duration, saved.bytes).into();
    let notice = card(
        "audio-saved",
        IconName::Mic,
        |theme| theme.secondary_foreground,
        title,
        text,
        cx,
    );
    window.push_notification(with_show(notice, take, saved), cx);
}

fn summary(duration: Duration, bytes: usize) -> String {
    format!("{} · {}", labels::spelled(duration), file_size(bytes))
}

/// O botão "Ver na nota".
fn with_show(notice: Notification, take: &Take, saved: &Saved) -> Notification {
    let (workspace, vault) = (take.workspace.clone(), take.vault.clone());
    let (mode, note) = (take.mode, saved.attached.note.clone());
    let after = saved.attached.after;
    notice.pr_0().action(move |_, _, cx| {
        let (workspace, vault, note) = (workspace.clone(), vault.clone(), note.clone());
        card_button("show-recording", t("audio.show_in_note"), cx).on_click(cx.listener(
            move |notification, _, window, cx| {
                notification.dismiss(window, cx);
                let _ = workspace.update(cx, |workspace, cx| {
                    let open = workspace.fs(cx).is_some_and(|fs| fs.root() == vault);
                    if open {
                        workspace.open_at(&note, Some(after..after), window, cx);
                    } else {
                        let (vault, note) = (vault.clone(), Some(note.clone()));
                        workspace.switch_vault(vault, mode, note, window, cx);
                    }
                });
            },
        ))
    })
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{InputError, RecordError, warning_of};

    #[test]
    fn each_problem_says_what_to_do() {
        let of = |error, windows| {
            let found = warning_of(&RecordError::Input(error), windows)?;
            Some((found.title, found.settings))
        };
        let none = Some(("audio.no_microphone.title", false));
        assert_eq!(of(InputError::NoDevice, true), none);
        assert_eq!(of(InputError::Lost, false), none);
        let unplugged = Some(("audio.unplugged.title", false));
        assert_eq!(of(InputError::Unplugged, true), unplugged);
        let windows = Some(("audio.denied.title", true));
        assert_eq!(of(InputError::Denied, true), windows);
        let linux = Some(("audio.denied.title_linux", false));
        assert_eq!(of(InputError::Denied, false), linux);
        assert_eq!(of(InputError::Other("x".into()), true), None);
        // Do computador, o aviso é sempre dele, e não do microfone.
        for (error, title) in [
            (InputError::Unplugged, "audio.output.unplugged.title"),
            (InputError::NoDevice, "audio.output.none.title"),
            (InputError::Denied, "audio.output.failed.title"),
            (InputError::Other("x".into()), "audio.output.failed.title"),
        ] {
            let found = warning_of(&RecordError::Computer(error), true).unwrap();
            assert_eq!((found.title, found.settings), (title, false));
        }
        let full = RecordError::Disk(std::io::ErrorKind::StorageFull);
        assert_eq!(warning_of(&full, true), None);
    }
}
