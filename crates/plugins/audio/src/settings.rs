//! A página "Notas de áudio" das configurações: o microfone que grava.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_shell::app;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::settings_page::Vault;
use scriba_shell::settings_page::model::{Page, Row, Section, keywords};
use scriba_shell::settings_page::parts;
use scriba_shell::settings_page::registry::{Group, SettingsPage, register_settings_page};
use scriba_shell::theme::metrics::SETTINGS_SELECT;

use crate::input::Input;
use crate::service;

/// O do Windows se chama assim; nos outros, "do sistema".
const HELP: &str = if cfg!(windows) {
    "settings.audio.microphone.help"
} else {
    "settings.audio.microphone.help_linux"
};

pub(crate) fn register(cx: &mut Registrar) {
    register_settings_page(
        cx,
        SettingsPage {
            group: Group::General,
            order: 30,
            build: page,
            takes_vault_sections: false,
        },
    );
}

fn page(_: &Vault, _: &App) -> Page {
    let words = keywords("settings.audio.microphone", Some(HELP));
    let row = Row::new(words, microphone_row);
    let card = Section::card("settings.audio.recording", vec![row]);
    Page::new("plugin.audio.title", IconName::Mic, vec![card])
}

/// Os microfones ligados. Perguntar ao driver pode demorar, então é fora da
/// interface.
struct Names(Vec<String>);

impl Names {
    fn read(input: Option<Arc<dyn Input>>, cx: &mut Context<Self>) -> Self {
        if let Some(input) = input {
            let listed = cx
                .background_executor()
                .spawn(async move { input.devices() });
            cx.spawn(async move |this, cx| {
                let names = listed.await;
                let _ = this.update(cx, |this, cx| {
                    this.0 = names;
                    cx.notify();
                });
            })
            .detach();
        }
        Self(Vec::new())
    }
}

fn microphone_row(window: &mut Window, cx: &mut App) -> Div {
    let input = service::input(cx);
    // O estado dura enquanto a linha é desenhada: a lista é lida a cada vez que
    // a página abre.
    let names = window.use_keyed_state("audio-microphones", cx, |_, cx| Names::read(input, cx));
    let system = (
        SharedString::default(),
        t("settings.audio.microphone.system"),
    );
    let listed = names.read(cx).0.iter().map(|name| {
        let name = SharedString::from(name.clone());
        (name.clone(), name)
    });
    let choices = std::iter::once(system).chain(listed).collect();
    let current = app::settings(cx).audio.microphone.clone();
    let control = parts::select(
        "audio-microphone",
        SETTINGS_SELECT,
        choices,
        current.unwrap_or_default().into(),
        choose,
        cx,
    );
    let help = parts::help(t(HELP), cx).into_any_element();
    let control = div()
        .debug_selector(|| "audio-microphone".to_owned())
        .child(control)
        .into_any_element();
    parts::option_row(t("settings.audio.microphone"), Some(help), control, cx)
}

/// O texto vazio volta ao microfone do sistema.
fn choose(name: SharedString, cx: &mut App) {
    let name = (!name.is_empty()).then(|| name.to_string());
    app::update_settings(cx, |settings| settings.audio.microphone = name);
}
