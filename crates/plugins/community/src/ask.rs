//! As perguntas sobre um plugin: instalar, aceitar mais permissões e
//! desinstalar.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _};
use gpui_kit::*;
use scriba_community::{Manifest, Origin};
use scriba_shell::i18n::{language, t, tf};
use scriba_shell::plugins::Question;
use scriba_shell::ui::question::{self, button};
use scriba_shell::views::host;

use crate::access::{self, Access};
use crate::service::{change, community};

fn question(title: SharedString, text: SharedString, ok: SharedString) -> Question {
    Question {
        title,
        text,
        ok,
        strong: None,
        other: None,
    }
}

/// Uma pergunta de dois botões, `<selector>-cancel` e `<selector>-ok`; Enter é o
/// segundo.
fn ask(
    [selector, cancel, ok]: [&'static str; 3],
    question: Question,
    stay: SharedString,
    middle: Option<AnyView>,
    agree: impl Fn(&mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let agree = Rc::new(agree);
    let (clicked, label) = (agree.clone(), question.ok.clone());
    let buttons = move |cx: &App| -> Vec<(&'static str, Button)> {
        let clicked = clicked.clone();
        let no = button(cancel, stay.clone(), cx)
            .ghost()
            .text_color(cx.theme().secondary_foreground)
            .on_click(|_, window, cx| window.close_dialog(cx));
        let yes = button(ok, label.clone(), cx)
            .primary()
            .font_semibold()
            .on_click(move |_, window, cx| {
                clicked(cx);
                window.close_dialog(cx);
            });
        vec![(cancel, no), (ok, yes)]
    };
    let enter = move |_: &mut Window, cx: &mut App| {
        agree(cx);
        true
    };
    question::ask_with(selector, question, middle, buttons, enter, window, cx);
}

/// "fulano · versão 1.2.0 · licença MIT".
pub(crate) fn about(manifest: &Manifest) -> SharedString {
    let version = manifest.version.to_string();
    let args = [
        ("author", manifest.author.as_str()),
        ("version", &version),
        ("license", &manifest.license),
    ];
    tf("community.about", &args)
}

/// As permissões, antes de instalar.
pub(crate) fn install(manifest: Manifest, origin: Origin, cx: &mut App) {
    host::with_workspace(cx, move |_, window, cx| {
        let name = manifest.name.get(language().code());
        let title = tf("community.install.title", &[("name", name)]);
        let records = community(cx).map(|community| community.read(cx).records().clone());
        let before = records.and_then(|mut records| records.plugins.remove(&manifest.id));
        let text = before.map_or_else(SharedString::default, |before| {
            let version = before.version.to_string();
            tf("community.install.replaces", &[("version", &version)])
        });
        let permissions = &manifest.permissions;
        let risk = access::may_send(permissions);
        let ok = if risk.is_some() {
            "community.install.anyway"
        } else {
            "community.install.ok"
        };
        let middle = cx.new(|_| Access {
            about: Some(about(&manifest)),
            lines: access::all(permissions, !manifest.contributes.blocks.is_empty()),
            risk,
        });
        let agree = move |cx: &mut App| {
            change(cx, |community, cx| match &origin {
                Origin::Catalog => community.install_from_catalog(&manifest, cx),
                Origin::Folder(_) => community.install(&manifest, origin.clone(), cx),
            });
        };
        ask(
            [
                "plugin-install",
                "plugin-install-cancel",
                "plugin-install-ok",
            ],
            question(title, text, t(ok)),
            t("dialog.cancel"),
            Some(middle.into()),
            agree,
            window,
            cx,
        );
    });
}

/// O que a versão de agora pede além do que já foi aceito.
pub(crate) fn more(manifest: Manifest, cx: &mut App) {
    host::with_workspace(cx, move |_, window, cx| {
        let community = community(cx).map(|community| community.read(cx).records().clone());
        let Some(record) = community.and_then(|mut it| it.plugins.remove(&manifest.id)) else {
            return;
        };
        let name = manifest.name.get(language().code());
        let title = tf("community.more.title", &[("name", name)]);
        let version = manifest.version.to_string();
        let text = tf("community.more.text", &[("version", &version)]);
        let added = record.not_accepted(&manifest);
        // O risco é da soma do que ele já tinha com o que quer agora.
        let risk = access::may_send(&manifest.permissions);
        let middle = cx.new(|_| Access {
            about: None,
            lines: access::added(&added, &record.permissions),
            risk,
        });
        let from_catalog = record.origin == Origin::Catalog;
        let (ok, stay) = if from_catalog {
            let version = record.version.to_string();
            let stay = tf("community.more.stay", &[("version", &version)]);
            (t("community.more.update"), stay)
        } else {
            (t("community.more.ok"), t("community.more.not_now"))
        };
        let agree = move |cx: &mut App| {
            change(cx, |community, cx| {
                if from_catalog {
                    community.update_from_catalog(&manifest, cx);
                } else {
                    community.permit(&manifest, cx);
                }
            });
        };
        ask(
            ["plugin-asks-more", "plugin-allow-cancel", "plugin-allow-ok"],
            question(title, text, ok),
            stay,
            Some(middle.into()),
            agree,
            window,
            cx,
        );
    });
}

pub(crate) fn uninstall(id: &str, window: &mut Window, cx: &mut App) {
    let Some(name) = community(cx).map(|community| community.read(cx).name(id)) else {
        return;
    };
    let title = tf("community.uninstall.title", &[("name", &name)]);
    let text = t("community.uninstall.text");
    let id = id.to_owned();
    let agree = move |cx: &mut App| {
        change(cx, |community, cx| community.uninstall(&id, cx));
    };
    ask(
        [
            "plugin-uninstall",
            "plugin-uninstall-cancel",
            "plugin-uninstall-ok",
        ],
        question(title, text, t("community.uninstall")),
        t("dialog.cancel"),
        None,
        agree,
        window,
        cx,
    );
}

/// Por que o plugin da pasta não serve.
pub(crate) fn not_installed(why: SharedString, window: &mut Window, cx: &mut App) {
    let close = "plugin-not-installed-ok";
    let question = question(t("community.install.refused"), why, t("community.close"));
    let buttons = move |cx: &App| {
        let button = button(close, t("community.close"), cx)
            .primary()
            .font_semibold()
            .on_click(|_, window, cx| window.close_dialog(cx));
        vec![(close, button)]
    };
    let selector = "plugin-not-installed";
    question::ask(selector, question, buttons, |_, _| true, window, cx);
}
