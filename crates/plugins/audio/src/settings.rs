//! A página "Notas de áudio" das configurações: o microfone que grava.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_shell::app;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::settings_page::Vault;
use scriba_shell::settings_page::model::{Page, Row, Section};
use scriba_shell::settings_page::parts;
use scriba_shell::settings_page::registry::{Group, SettingsPage, register_settings_page};
use scriba_shell::theme::metrics::SETTINGS_SELECT;

use crate::input::{Device, Input};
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
    let row = Row::option("settings.audio.microphone", Some(HELP), microphone_control);
    let card = Section::card("settings.audio.recording", vec![row]);
    Page::new("plugin.audio.title", IconName::Mic, vec![card])
}

/// Os microfones ligados. Perguntar ao driver pode demorar, então é fora da
/// interface.
struct Listed(Vec<Device>);

impl Listed {
    fn read(input: Option<Arc<dyn Input>>, cx: &mut Context<Self>) -> Self {
        if let Some(input) = input {
            let listed = cx
                .background_executor()
                .spawn(async move { input.devices() });
            cx.spawn(async move |this, cx| {
                let devices = listed.await;
                let _ = this.update(cx, |this, cx| {
                    this.0 = devices;
                    cx.notify();
                });
            })
            .detach();
        }
        Self(Vec::new())
    }
}

fn microphone_control(window: &mut Window, cx: &mut App) -> Div {
    let input = service::input(cx);
    // O estado dura enquanto a linha é desenhada: a lista é lida a cada vez que
    // a página abre.
    let devices = window.use_keyed_state("audio-microphones", cx, |_, cx| Listed::read(input, cx));
    let system = (
        SharedString::default(),
        t("settings.audio.microphone.system"),
    );
    let listed = devices.read(cx).0.iter().map(|device| {
        let (id, name) = (device.id.clone(), device.name.clone());
        (SharedString::from(id), SharedString::from(name))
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
    div()
        .debug_selector(|| "audio-microphone".to_owned())
        .child(control)
}

/// O texto vazio volta ao microfone do sistema.
fn choose(id: SharedString, cx: &mut App) {
    let id = (!id.is_empty()).then(|| id.to_string());
    app::update_settings(cx, |settings| settings.audio.microphone = id);
}
