//! Os avisos de um plugin: o que ele diz, o que deu errado e que ele parou. O
//! nome dele vai sempre no título, para não se passar pelo Scriba.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Theme, WindowExt as _};
use gpui_kit::{App, Context, SharedString, Styled as _, Window};
use scriba_community::Failure;
use scriba_core::update::Version;
use scriba_plugin_api::Reply;
use scriba_shell::i18n::{t, tf};
use scriba_shell::ui::notice::{card, card_button};
use scriba_shell::views::host;

use crate::drawing::explain;
use crate::service::community;
use crate::tab;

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

fn warning(
    selector: &'static str,
    title: SharedString,
    text: SharedString,
    cx: &App,
) -> Notification {
    let color = |theme: &Theme| theme.warning;
    card(selector, IconName::TriangleAlert, color, title, text, cx)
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
        host::with_workspace(cx, |_, window, cx| {
            let notice = warning("plugin-problem", name, why.into(), cx);
            window.push_notification(keyed(plugin, notice), cx);
        });
    }
}

/// O plugin falhou demais e foi desligado. O registro dele diz por quê.
pub(crate) fn turned_off(plugin: &str, cx: &mut App) {
    let title = tf("community.off.title", &[("name", &name(plugin, cx))]);
    host::with_workspace(cx, |_, window, cx| {
        let shown = plugin.to_owned();
        let notice = warning("plugin-off", title, t("community.off.text"), cx)
            .pr_0()
            .action(move |_, _, cx| log_button("community.log.show", shown.clone(), cx));
        window.push_notification(keyed(plugin, notice), cx);
    });
}

/// O catálogo bloqueou a versão instalada.
pub(crate) fn blocked(plugin: &str, name: &str, version: &Version, cx: &mut App) {
    let args = [("name", name), ("version", &version.to_string())];
    let title = tf("community.blocked.title", &args);
    let text = t("community.blocked.text");
    refused(
        "plugin-blocked",
        plugin,
        title,
        text,
        cx,
        Some("community.blocked.why"),
    );
}

/// O pacote do catálogo não serviu. Nada foi gravado.
pub(crate) fn not_from_catalog(plugin: &str, name: &str, why: String, cx: &mut App) {
    let title = tf("community.not_installed", &[("name", name)]);
    refused(
        "plugin-not-from-catalog",
        plugin,
        title,
        why.into(),
        cx,
        None,
    );
}

/// Um aviso de perigo; `button` abre o cartão do plugin.
fn refused(
    selector: &'static str,
    plugin: &str,
    title: SharedString,
    text: SharedString,
    cx: &mut App,
    button: Option<&'static str>,
) {
    let plugin = plugin.to_owned();
    host::with_workspace(cx, move |_, window, cx| {
        let color = |theme: &Theme| theme.danger;
        let mut notice = card(selector, IconName::ShieldAlert, color, title, text, cx);
        if let Some(label) = button {
            let shown = plugin.clone();
            notice = notice
                .pr_0()
                .action(move |_, _, cx| log_button(label, shown.clone(), cx));
        }
        window.push_notification(keyed(&plugin, notice), cx);
    });
}

fn log_button(label: &'static str, plugin: String, cx: &mut Context<Notification>) -> Button {
    let label = t(label);
    let show = cx.listener(move |notice, _, window, cx| {
        notice.dismiss(window, cx);
        // Depois do clique: dentro dele a janela já está em uso.
        let plugin = plugin.clone();
        cx.defer(move |cx| tab::show_log(&plugin, cx));
    });
    card_button("plugin-off-log", label, cx).on_click(show)
}
