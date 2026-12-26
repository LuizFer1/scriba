//! Avisos discretos dentro da janela.

use gpui_kit::assets::IconName;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, WindowExt as _};
use gpui_kit::*;

use crate::i18n::t;

/// Um aviso discreto dentro da janela.
pub fn notice(window: &mut Window, cx: &mut App, key: &str) {
    window.push_notification(Notification::new().message(t(key)), cx);
}

/// Um aviso que pede uma ação, com o círculo de alerta.
pub fn warn(window: &mut Window, cx: &mut App, key: &str) {
    let color = cx.theme().warning;
    notice_with(IconName::CircleAlert, color, window, cx, key);
}

/// Um aviso de que deu certo, com o visto verde.
pub fn done(window: &mut Window, cx: &mut App, key: &str) {
    let color = cx.theme().success;
    notice_with(IconName::CircleCheck, color, window, cx, key);
}

/// O aviso com um ícone colorido.
pub fn notice_with(icon: IconName, color: Hsla, window: &mut Window, cx: &mut App, key: &str) {
    let icon = Icon::new(icon).text_color(color);
    window.push_notification(Notification::new().message(t(key)).icon(icon), cx);
}
