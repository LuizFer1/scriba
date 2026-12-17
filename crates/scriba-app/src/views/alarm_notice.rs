//! Aviso de alarme dentro da janela (P23): no canto inferior direito, com as
//! mesmas ações da notificação do sistema. Fechar o aviso não dispensa o
//! alarme, que segue no painel e no sino.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Sizable as _, WindowExt as _, h_flex};
use gpui_kit::*;
use scriba_core::time::alarms::{Key, Snooze};

use super::Services;
use super::host;
use crate::i18n::t;

/// Marca dos avisos de alarme e de fim de fase, para fechá-los juntos.
struct AlarmNotice;

#[derive(Clone, Copy)]
pub(super) enum Act {
    Snooze(Snooze),
    Dismiss,
}

const ACTIONS: [(&str, &str, Act); 4] = [
    ("snooze5", "alarm.toast.snooze5", Act::Snooze(Snooze::Five)),
    ("snooze10", "alarm.toast.snooze10", Act::Snooze(Snooze::Ten)),
    (
        "snooze15",
        "alarm.toast.snooze15",
        Act::Snooze(Snooze::Fifteen),
    ),
    ("dismiss", "alarm.dismiss", Act::Dismiss),
];

fn base(tag: &str, title: String, body: String) -> Notification {
    Notification::new()
        .id1::<AlarmNotice>(SharedString::from(tag.to_owned()))
        .title(title)
        .message(body)
        .placement(Anchor::BottomRight)
}

/// Aplica a ação ao alarme e fecha o aviso dele.
pub(super) fn act(action: Act, key: &Key, window: &mut Window, cx: &mut App) {
    let alarms = cx.global::<Services>().alarms.clone();
    let tag = alarms.read(cx).tag_of(key);
    alarms.update(cx, |alarms, cx| match action {
        Act::Snooze(snooze) => alarms.snooze(key, snooze, cx),
        Act::Dismiss => alarms.dismiss(key, cx),
    });
    if let Some(tag) = tag {
        window.remove_notification1::<AlarmNotice>(SharedString::from(tag), cx);
    }
}

/// Aplica a ação ao primeiro alarme pendente (comandos e atalhos).
pub(super) fn act_on_first(action: Act, window: &mut Window, cx: &mut App) {
    let now = host::now(cx);
    let first = cx
        .global::<Services>()
        .alarms
        .read(cx)
        .pending(&now)
        .into_iter()
        .next();
    if let Some(firing) = first {
        act(action, &firing.key, window, cx);
    }
}

/// Se há algum aviso na janela: sem ele, a tecla de fechar é de outro.
pub fn is_open(window: &mut Window, cx: &mut App) -> bool {
    !window.notifications(cx).is_empty()
}

/// Fecha os avisos, sem dispensar nada.
pub(super) fn close_all(window: &mut Window, cx: &mut App) {
    window.remove_notification::<AlarmNotice>(cx);
}

/// Mostra o aviso de um alarme na janela principal, se há uma.
pub(super) fn show_alarm(tag: String, key: Key, title: String, body: String, cx: &mut App) {
    host::with_workspace(cx, |_, window, cx| {
        let note = base(&tag, title, body)
            .autohide(false)
            .content(move |_, _, _| buttons(&key));
        window.push_notification(note, cx);
    });
}

/// Mostra o fim de uma fase do pomodoro, sem adiar.
pub(super) fn show_phase(title: String, body: String, cx: &mut App) {
    host::with_workspace(cx, |_, window, cx| {
        window.push_notification(base("pomodoro", title, body), cx);
    });
}

fn buttons(key: &Key) -> AnyElement {
    h_flex()
        .debug_selector(|| "alarm-notice".to_owned())
        .gap_2()
        .mt_2()
        .children(ACTIONS.into_iter().map(|(id, label, action)| {
            let key = key.clone();
            div()
                .debug_selector(move || format!("alarm-notice-{id}"))
                .child(
                    Button::new(id)
                        .xsmall()
                        .outline()
                        .label(t(label))
                        .on_click(move |_, window, cx| act(action, &key, window, cx)),
                )
        }))
        .into_any_element()
}
