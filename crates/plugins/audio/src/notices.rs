//! Os avisos de uma gravação: onde ela entrou, ou por que não deu.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, Theme, WindowExt as _};
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::{
    AUDIO_GAP, AUDIO_LINE_HEIGHT, AUDIO_NAME_TEXT, AUDIO_NOTICE_PADDING, AUDIO_TIME_TEXT,
    AUDIO_TOAST_ICON, AUDIO_TOAST_PADDING_X,
};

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
        notice = notice.pr_0().action(|_, _, cx| {
            view::notice_button("open-microphone-settings", "audio.open_settings", cx).on_click(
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
    card(IconName::MicOff, |theme| theme.warning, t(title), text, cx)
}

/// Um aviso com o desenho do canvas. Com botão, quem chama tira a folga da
/// direita: o componente já põe uma depois dele.
fn card(
    icon: IconName,
    color: fn(&Theme) -> Hsla,
    title: SharedString,
    text: SharedString,
    cx: &App,
) -> Notification {
    Notification::new()
        .border_color(cx.theme().input)
        .px(zoomed(cx, AUDIO_TOAST_PADDING_X))
        .py(zoomed(cx, AUDIO_NOTICE_PADDING))
        .content(move |_, _, cx| {
            let theme = cx.theme();
            let icon = Icon::new(icon)
                .flex_none()
                .size(zoomed(cx, AUDIO_TOAST_ICON))
                .text_color(color(theme));
            let title = div()
                .text_size(zoomed(cx, AUDIO_NAME_TEXT))
                .font_semibold()
                .child(title.clone());
            let text = div()
                .text_size(zoomed(cx, AUDIO_TIME_TEXT))
                .text_color(theme.secondary_foreground)
                .child(text.clone());
            div()
                .flex()
                .items_center()
                .gap(zoomed(cx, AUDIO_GAP))
                .line_height(relative(AUDIO_LINE_HEIGHT))
                .child(icon)
                .child(div().flex_1().min_w_0().child(title).child(text))
                .into_any_element()
        })
}

fn tell_lost(take: &Take, saved: &Saved, window: &mut Window, cx: &mut App) {
    let length = view::spelled(saved.duration);
    let text = tf("audio.lost.text", &[("time", &length)]);
    let notice = warning("audio.lost.title", text, cx);
    window.push_notification(with_show(notice, take, saved), cx);
}

fn tell_saved(take: &Take, saved: &Saved, window: &mut Window, cx: &mut App) {
    let title = tf("audio.saved_in", &[("note", saved.attached.note.stem())]);
    let text = summary(saved.duration, saved.bytes).into();
    let notice = card(
        IconName::Mic,
        |theme| theme.secondary_foreground,
        title,
        text,
        cx,
    );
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
    notice.pr_0().action(move |_, _, cx| {
        let (workspace, vault, note) = (workspace.clone(), vault.clone(), note.clone());
        view::notice_button("show-recording", "audio.show_in_note", cx).on_click(cx.listener(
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
