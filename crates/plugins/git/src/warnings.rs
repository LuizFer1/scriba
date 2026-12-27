//! Os avisos da janela sobre o que parou a sincronização. O que é pergunta
//! fica em `questions`.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, WindowExt as _};
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::*;
use scriba_shell::views::header::content;
use scriba_shell::views::host;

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
    Some(Warning {
        state,
        icon: IconName::TriangleAlert,
        alert: true,
        title: t(title),
        text: t(text),
        action: Some(Action::Retry),
    })
}

/// O aviso de uma parada; nenhum se ela é uma pergunta, ou se não há o que a
/// pessoa fazer aqui. `unsent` é quantos arquivos foram guardados e não foram enviados.
pub(crate) fn of(stop: &Stop, unsent: usize) -> Option<Warning> {
    let Stop::Error(error) = stop else {
        return None;
    };
    let warn = |state, icon, title: &str, text, action| Warning {
        state,
        icon,
        alert: true,
        title: t(title),
        text,
        action: Some(action),
    };
    let failed = |text, action| {
        let icon = IconName::TriangleAlert;
        warn("git-warn-failed", icon, "git.warn.failed", text, action)
    };
    Some(match error {
        GitError::Identity | GitError::Cancelled | GitError::NotInstalled | GitError::TooOld(_) => {
            return None;
        }
        GitError::Offline => {
            let text = match unsent {
                0 => t("git.warn.offline.later"),
                _ => {
                    let form = if unsent == 1 { "one" } else { "other" };
                    let count = unsent.to_string();
                    tf(&format!("git.warn.offline.{form}"), &[("count", &count)])
                }
            };
            warn(
                "git-warn-offline",
                IconName::CloudOff,
                "git.warn.offline",
                text,
                Action::Retry,
            )
        }
        GitError::Denied(message) => warn(
            "git-warn-denied",
            IconName::Key,
            "git.warn.denied",
            t("git.warn.denied.text"),
            Action::Response(message.clone().into()),
        ),
        GitError::Rejected => warn(
            "git-warn-rejected",
            IconName::RefreshCw,
            "git.warn.advanced",
            t("git.warn.advanced.later"),
            Action::Retry,
        ),
        GitError::Blocked(files) => {
            let text = match files.is_empty() {
                true => t("git.warn.blocked.changed"),
                false => files.join("\n").into(),
            };
            let icon = IconName::TriangleAlert;
            warn(
                "git-warn-blocked",
                icon,
                "git.warn.blocked",
                text,
                Action::Retry,
            )
        }
        GitError::Busy(_) => failed(t("git.busy"), Action::Retry),
        GitError::Address => failed(t("git.warn.address"), Action::Retry),
        GitError::Timeout => failed(t("git.warn.timeout"), Action::Retry),
        GitError::Other { message, .. } => failed(
            t("git.warn.failed.text"),
            Action::Response(message.clone().into()),
        ),
    })
}

/// O de uma configuração que não foi gravada, por `error` ou, sem ele, por
/// haver uma sincronização em curso. Sem botão que sincronize.
pub(crate) fn not_saved(error: Option<&GitError>) -> Warning {
    let (text, action) = match error {
        None => (t("git.warn.not_saved.syncing"), None),
        Some(GitError::Address) => (t("git.warn.address"), None),
        Some(GitError::Busy(_)) => (t("git.busy"), None),
        Some(GitError::Timeout) => (t("git.warn.timeout"), None),
        Some(GitError::Other { message, .. }) => (
            t("git.warn.failed.text"),
            Some(Action::Response(message.clone().into())),
        ),
        Some(_) => (t("git.warn.failed.text"), None),
    };
    Warning {
        state: "git-warn-not-saved",
        icon: IconName::TriangleAlert,
        alert: true,
        title: t("git.warn.not_saved"),
        text,
        action,
    }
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
