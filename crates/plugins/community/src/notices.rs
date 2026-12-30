//! Os avisos de um plugin: o que ele diz, o que deu errado e que ele parou. O
//! nome dele vai sempre no título, para não se passar pelo Scriba.

use gpui_kit::assets::IconName;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Theme, WindowExt as _};
use gpui_kit::{App, SharedString, Window};
use scriba_community::Failure;
use scriba_plugin_api::Reply;
use scriba_shell::i18n::{t, tf};
use scriba_shell::ui::notice::card;
use scriba_shell::views::host;

use crate::drawing::explain;
use crate::service::community;

/// O maior aviso de um plugin, em caracteres.
const LONGEST: usize = 300;

/// Os avisos de um plugin: o novo toma o lugar do anterior.
struct Said;

fn name(plugin: &str, cx: &App) -> SharedString {
    let community = community(cx);
    let name = community.map(|community| community.read(cx).name(plugin));
    name.unwrap_or_default().into()
}

fn keyed(plugin: &str, notice: Notification) -> Notification {
    notice.id1::<Said>(SharedString::from(plugin.to_owned()))
}

/// O aviso que o plugin pediu.
pub(crate) fn say(plugin: &str, text: &str, window: &mut Window, cx: &mut App) {
    let clean = text.chars().map(|c| if c.is_control() { ' ' } else { c });
    let text: String = clean.take(LONGEST).collect();
    if text.trim().is_empty() {
        return;
    }
    let color = |theme: &Theme| theme.secondary_foreground;
    let title = name(plugin, cx);
    let notice = card(
        "plugin-notice",
        IconName::Blocks,
        color,
        title,
        text.into(),
        cx,
    );
    window.push_notification(keyed(plugin, notice), cx);
}

fn warn(
    plugin: &str,
    selector: &'static str,
    title: SharedString,
    text: SharedString,
    cx: &mut App,
) {
    host::with_workspace(cx, |_, window, cx| {
        let color = |theme: &Theme| theme.warning;
        let notice = card(selector, IconName::TriangleAlert, color, title, text, cx);
        window.push_notification(keyed(plugin, notice), cx);
    });
}

/// O que deu errado num comando, se deu.
pub(crate) fn report(plugin: &str, result: Result<Reply, Failure>, cx: &mut App) {
    let name = name(plugin, cx);
    let why = match result {
        Ok(reply) => reply.error,
        Err(Failure::Stopped) => None,
        Err(failure) => Some(explain(&name, &failure)),
    };
    if let Some(why) = why {
        warn(plugin, "plugin-problem", name, why.into(), cx);
    }
}

/// O plugin falhou demais e foi desligado.
pub(crate) fn turned_off(plugin: &str, cx: &mut App) {
    let title = tf("community.off.title", &[("name", &name(plugin, cx))]);
    warn(plugin, "plugin-off", title, t("community.off.text"), cx);
}
