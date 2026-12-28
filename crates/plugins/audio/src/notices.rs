//! Os avisos de uma gravação: onde ela entrou, ou por que não deu.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_shell::i18n::{file_size, t, tf};
use scriba_shell::ui::notice::{card, card_button};
use scriba_shell::workspace::panels::VaultMode;
use scriba_shell::workspace::{Attached, Workspace};

use crate::input::InputError;
use crate::labels;
use crate::recorder::RecordError;
use crate::service::{Saved, Take};

pub(crate) fn fail(key: &str, window: &mut Window, cx: &mut App) {
    window.push_notification(Notification::error(t(key)).title(t("error.title")), cx);
}

/// Os avisos do fim de uma gravação.
pub(crate) fn tell(
    take: &Take,
    saved: Result<Option<Saved>, ()>,
    failure: Option<RecordError>,
    window: &mut Window,
    cx: &mut App,
) {
    let lost = failure == Some(RecordError::Input(InputError::Lost));
    // O que se ouviu até o microfone sumir entrou: um aviso só diz as duas coisas.
    if lost && let Ok(Some(saved)) = &saved {
        tell_lost(take, saved, window, cx);
        return;
    }
    if let Some(failure) = failure {
        tell_problem(&failure, window, cx);
    }
    match saved {
        Ok(Some(saved)) => tell_saved(take, &saved, window, cx),
        Ok(None) => {}
        Err(()) => fail("audio.error.save", window, cx),
    }
}

/// O aviso de um problema com o microfone.
#[derive(Debug, PartialEq, Eq)]
struct Warning {
    title: &'static str,
    text: &'static str,
    /// Se leva o botão "Abrir configurações": só o Windows tem a página.
    settings: bool,
}

/// `None` se a falha não é do microfone.
fn warning_of(failure: &RecordError, windows: bool) -> Option<Warning> {
    let RecordError::Input(error) = failure else {
        return None;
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

fn tell_problem(failure: &RecordError, window: &mut Window, cx: &mut App) {
    let Some(problem) = warning_of(failure, cfg!(windows)) else {
        fail("audio.error.record", window, cx);
        return;
    };
    let mut notice = warning(problem.title, t(problem.text), cx);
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

fn tell_lost(take: &Take, saved: &Saved, window: &mut Window, cx: &mut App) {
    let length = labels::spelled(saved.duration);
    let text = tf("audio.lost.text", &[("time", &length)]);
    let notice = warning("audio.lost.title", text, cx);
    window.push_notification(with_show(notice, "show-recording", shown(take, saved)), cx);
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
    window.push_notification(with_show(notice, "show-recording", shown(take, saved)), cx);
}

fn summary(duration: Duration, bytes: usize) -> String {
    format!("{} · {}", labels::spelled(duration), file_size(bytes))
}

/// O que entrou numa nota, e de que janela ela é.
pub(crate) struct Shown {
    pub workspace: WeakEntity<Workspace>,
    pub vault: PathBuf,
    pub mode: VaultMode,
    pub attached: Attached,
}

fn shown(take: &Take, saved: &Saved) -> Shown {
    Shown {
        workspace: take.workspace.clone(),
        vault: take.vault.clone(),
        mode: take.mode,
        attached: Attached {
            note: saved.attached.note.clone(),
            after: saved.attached.after,
        },
    }
}

/// O botão "Ver na nota", que leva até `shown`; `id` o nomeia nos testes.
pub(crate) fn with_show(notice: Notification, id: &'static str, shown: Shown) -> Notification {
    let Shown {
        workspace,
        vault,
        mode,
        attached: Attached { note, after },
    } = shown;
    notice.pr_0().action(move |_, _, cx| {
        let (workspace, vault, note) = (workspace.clone(), vault.clone(), note.clone());
        card_button(id, t("audio.show_in_note"), cx).on_click(cx.listener(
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
    fn each_microphone_problem_says_what_to_do() {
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
        let full = RecordError::Disk(std::io::ErrorKind::StorageFull);
        assert_eq!(warning_of(&full, true), None);
    }
}
