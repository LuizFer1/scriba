//! Os avisos de uma gravação: onde ela entrou, ou por que não deu.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, WindowExt as _};
use gpui_kit::*;
use scriba_shell::i18n::{t, tf};

use crate::input::InputError;
use crate::recorder::RecordError;
use crate::service::{Saved, Take};
use crate::view;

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
        notice = notice.action(|_, _, cx| {
            Button::new("open-microphone-settings")
                .debug_selector(|| "open-microphone-settings".to_owned())
                .outline()
                .label(t("audio.open_settings"))
                .on_click(cx.listener(|notification, _, window, cx| {
                    notification.dismiss(window, cx);
                    cx.open_url("ms-settings:privacy-microphone");
                }))
        });
    }
    window.push_notification(notice, cx);
}

fn warning(title: &str, text: SharedString, cx: &App) -> Notification {
    Notification::new()
        .icon(Icon::new(IconName::MicOff).text_color(cx.theme().warning))
        .title(t(title))
        .message(text)
}

fn tell_lost(take: &Take, saved: &Saved, window: &mut Window, cx: &mut App) {
    let length = view::spelled(saved.duration);
    let text = tf("audio.lost.text", &[("time", &length)]);
    let notice = warning("audio.lost.title", text, cx);
    window.push_notification(with_show(notice, take, saved), cx);
}

fn tell_saved(take: &Take, saved: &Saved, window: &mut Window, cx: &mut App) {
    let title = tf("audio.saved_in", &[("note", saved.attached.note.stem())]);
    let notice = Notification::new()
        .icon(Icon::new(IconName::Mic))
        .title(title)
        .message(summary(saved.duration, saved.bytes));
    window.push_notification(with_show(notice, take, saved), cx);
}

fn summary(duration: Duration, bytes: usize) -> String {
    format!("{} · {}", view::spelled(duration), view::size(bytes))
}

/// O botão "Ver na nota".
fn with_show(notice: Notification, take: &Take, saved: &Saved) -> Notification {
    let (workspace, vault) = (take.workspace.clone(), take.vault.clone());
    let (mode, note) = (take.mode, saved.attached.note.clone());
    let after = saved.attached.after;
    notice.action(move |_, _, cx| {
        let (workspace, vault, note) = (workspace.clone(), vault.clone(), note.clone());
        Button::new("show-recording")
            .debug_selector(|| "show-recording".to_owned())
            .outline()
            .label(t("audio.show_in_note"))
            .on_click(cx.listener(move |notification, _, window, cx| {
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
            }))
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
