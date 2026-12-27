//! Os avisos da janela sobre o que parou a sincronização. O que é pergunta
//! fica em `questions`.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, WindowExt as _};
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::theme::metrics::*;
use scriba_shell::views::header::content;
use scriba_shell::views::host;

use crate::summary::counted;
use crate::{GitError, Mode, Stop, questions, shared};

/// Um aviso do Git por vez na janela.
struct GitNotice;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Warning {
    /// Nomeia o aviso, também para os testes.
    state: &'static str,
    icon: IconName,
    /// Ícone na cor de alerta.
    alert: bool,
    title: SharedString,
    text: SharedString,
    action: Option<Action>,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Retry,
    /// Mostra o que o Git disse, já sem senhas.
    Response(SharedString),
}

/// O de quando o outro lado avança no meio e a sincronização começa de novo.
pub(crate) fn advanced() -> Warning {
    Warning {
        state: "git-warn-advanced",
        icon: IconName::RefreshCw,
        alert: false,
        title: t("git.warn.advanced"),
        text: t("git.warn.advanced.now"),
        action: None,
    }
}

/// O de uma pergunta que não abriu, para a sincronização não parar calada. O
/// conflito não precisa: a barra de status o mostra.
pub(crate) fn waiting(stop: &Stop) -> Option<Warning> {
    let (state, title, text) = match stop {
        Stop::OtherHistory => (
            "git-warn-history",
            "git.warn.history",
            "git.warn.history.text",
        ),
        Stop::Error(GitError::Identity) => {
            ("git-warn-signer", "git.warn.signer", "git.warn.signer.text")
        }
        _ => return None,
    };
    Some(alert(
        state,
        IconName::TriangleAlert,
        title,
        t(text),
        Some(Action::Retry),
    ))
}

fn alert(
    state: &'static str,
    icon: IconName,
    title: &str,
    text: SharedString,
    action: Option<Action>,
) -> Warning {
    Warning {
        state,
        icon,
        alert: true,
        title: t(title),
        text,
        action,
    }
}

/// O aviso de uma parada; nenhum se ela é uma pergunta, ou se não há o que a
/// pessoa fazer aqui. `unsent` é quantos arquivos foram guardados e não foram enviados.
pub(crate) fn of(stop: &Stop, unsent: usize) -> Option<Warning> {
    let Stop::Error(error) = stop else {
        return None;
    };
    let retry = Some(Action::Retry);
    let (state, icon, title, text, action) = match error {
        GitError::Identity | GitError::Cancelled | GitError::NotInstalled | GitError::TooOld(_) => {
            return None;
        }
        GitError::Offline => {
            let text = match unsent {
                0 => t("git.warn.offline.later"),
                _ => counted("git.warn.offline", unsent).into(),
            };
            let icon = IconName::CloudOff;
            ("git-warn-offline", icon, "git.warn.offline", text, retry)
        }
        GitError::Denied(message) => {
            let text = t("git.warn.denied.text");
            let action = response_of(message);
            let icon = IconName::Key;
            ("git-warn-denied", icon, "git.warn.denied", text, action)
        }
        GitError::Rejected => {
            let text = t("git.warn.advanced.later");
            let icon = IconName::RefreshCw;
            ("git-warn-rejected", icon, "git.warn.advanced", text, retry)
        }
        GitError::Blocked(files) => {
            let text = match files.is_empty() {
                true => t("git.warn.blocked.changed"),
                false => files.join("\n").into(),
            };
            let icon = IconName::TriangleAlert;
            ("git-warn-blocked", icon, "git.warn.blocked", text, retry)
        }
        error => {
            let (text, response) = reason(error);
            let icon = IconName::TriangleAlert;
            let action = response.or(retry);
            ("git-warn-failed", icon, "git.warn.failed", text, action)
        }
    };
    Some(alert(state, icon, title, text, action))
}

fn response_of(message: &str) -> Option<Action> {
    Some(Action::Response(message.to_owned().into()))
}

/// Por que uma operação falhou e, se há, o que o Git respondeu.
fn reason(error: &GitError) -> (SharedString, Option<Action>) {
    match error {
        GitError::Busy(_) => (t("git.busy"), None),
        GitError::Address => (t("git.warn.address"), None),
        GitError::Timeout => (t("git.warn.timeout"), None),
        GitError::Other { message, .. } => (t("git.warn.failed.text"), response_of(message)),
        _ => (t("git.warn.failed.text"), None),
    }
}

/// O de uma configuração que não foi gravada, por `error` ou, sem ele, por
/// haver uma sincronização em curso. Sem botão que sincronize.
pub(crate) fn not_saved(error: Option<&GitError>) -> Warning {
    let (text, action) = match error {
        None => (t("git.warn.not_saved.syncing"), None),
        Some(error) => reason(error),
    };
    let icon = IconName::TriangleAlert;
    alert(
        "git-warn-not-saved",
        icon,
        "git.warn.not_saved",
        text,
        action,
    )
}

/// Troca o aviso do Git na janela, ou o tira.
pub(crate) fn show(warning: Option<Warning>, window: &mut Window, cx: &mut App) {
    let Some(warning) = warning else {
        return window.remove_notification::<GitNotice>(cx);
    };
    let color = match warning.alert {
        true => cx.theme().warning,
        false => cx.theme().secondary_foreground,
    };
    let note = Notification::new()
        .id::<GitNotice>()
        .icon(Icon::new(warning.icon).text_color(color))
        .title(warning.title)
        .message(warning.text)
        // Com um botão, fica até a pessoa ver.
        .autohide(warning.action.is_none());
    let (state, action) = (warning.state, warning.action);
    let vault = shared(cx).read(cx).vault().map(Path::to_owned);
    let note = note.content(move |_, _, cx| {
        let button = action
            .clone()
            .map(|action| button(action, vault.clone(), cx));
        div()
            .debug_selector(move || state.to_owned())
            .children(button)
            .into_any_element()
    });
    window.push_notification(note, cx);
}

fn button(action: Action, vault: Option<PathBuf>, cx: &mut Context<Notification>) -> Div {
    let theme = cx.theme();
    let label = t(match action {
        Action::Retry => "git.warn.retry",
        Action::Response(_) => "git.response.show",
    });
    let button = Button::new("git-warning-action")
        .outline()
        .bg(theme.popover)
        .border_color(theme.input)
        .h(zoomed(cx, BUTTON_HEIGHT - 4.))
        .px(zoomed(cx, SPACE_3))
        .mt(zoomed(cx, SPACE_2));
    let button = content(button, None, label, TEXT_BODY, cx).on_click(cx.listener(
        move |note, _, window, cx| match &action {
            Action::Retry => {
                note.dismiss(window, cx);
                // Só o vault que falhou é sincronizado de novo.
                if shared(cx).read(cx).vault() != vault.as_deref() {
                    return;
                }
                // Depois do clique: dentro dele a janela já está em uso.
                cx.defer(|cx| {
                    host::with_workspace(cx, |workspace, window, cx| {
                        crate::service::sync(workspace, Mode::Asked, window, cx)
                    });
                });
            }
            Action::Response(message) => questions::response(message.clone(), window, cx),
        },
    ));
    div()
        .debug_selector(|| "git-warning-action".to_owned())
        .child(button)
}

#[cfg(test)]
mod tests {
    use scriba_shell::i18n::{self, Lang};

    use super::{Action, not_saved, of};
    use crate::{GitError, Operation, Stop};

    #[test]
    fn a_setting_not_saved_never_offers_to_sync() {
        let busy = GitError::Busy(Operation::IndexLock);
        for error in [GitError::Address, GitError::Timeout, busy] {
            assert_eq!(not_saved(Some(&error)).action, None);
        }
        assert_eq!(not_saved(None).action, None);
    }

    #[test]
    fn each_stop_says_its_text() {
        i18n::add(crate::PLUGIN.locales);
        i18n::set_language(Lang::PtBr);
        let said = |error, unsent| {
            let warning = of(&Stop::Error(error), unsent).unwrap();
            format!("{}. {}", warning.title, warning.text)
        };
        assert_eq!(
            said(GitError::Offline, 4),
            "Sem conexão com o repositório. 4 notas guardadas aqui. O envio fica para a próxima."
        );
        assert_eq!(
            said(GitError::Denied("fatal".to_owned()), 0),
            "O repositório recusou o acesso. Entre na sua conta pelo Git uma vez e tente de novo."
        );
        assert_eq!(
            said(GitError::Rejected, 0),
            "Chegaram mudanças novas. O envio fica para a próxima."
        );
        let denied = of(&Stop::Error(GitError::Denied("fatal: x".to_owned())), 0).unwrap();
        assert_eq!(denied.action, Some(Action::Response("fatal: x".into())));
        assert_eq!(of(&Stop::Error(GitError::Cancelled), 0), None);
        // O que é pergunta não vira aviso.
        assert_eq!(of(&Stop::OtherHistory, 0), None);
    }
}
