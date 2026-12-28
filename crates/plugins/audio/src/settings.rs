//! A página "Notas de áudio" das configurações: o microfone que grava.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_shell::app;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::settings::Microphone;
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
    let pinned = app::settings(cx).audio.microphone.as_ref();
    let choices = offered(&devices.read(cx).0, pinned);
    let current = pinned.map(|microphone| microphone.id.clone());
    let picked = choices.clone();
    let control = parts::select(
        "audio-microphone",
        SETTINGS_SELECT,
        choices,
        current.unwrap_or_default().into(),
        move |id, cx| choose(id, &picked, cx),
        cx,
    );
    div()
        .debug_selector(|| "audio-microphone".to_owned())
        .child(control)
}

/// O do sistema, os ligados e o fixado, que segue na lista com o nome guardado
/// enquanto não aparece entre eles.
pub(crate) fn offered(
    listed: &[Device],
    pinned: Option<&Microphone>,
) -> Vec<(SharedString, SharedString)> {
    let system = (
        SharedString::default(),
        t("settings.audio.microphone.system"),
    );
    let missing = pinned.filter(|pinned| listed.iter().all(|device| device.id != pinned.id));
    let devices = listed
        .iter()
        .map(|device| (&device.id, &device.name))
        .chain(missing.map(|pinned| (&pinned.id, &pinned.name)))
        .map(|(id, name)| (id.clone().into(), name.clone().into()));
    std::iter::once(system).chain(devices).collect()
}

/// O texto vazio volta ao microfone do sistema.
fn choose(id: SharedString, choices: &[(SharedString, SharedString)], cx: &mut App) {
    let microphone = choices
        .iter()
        .find(|(value, _)| !value.is_empty() && *value == id)
        .map(|(id, name)| Microphone {
            id: id.to_string(),
            name: name.to_string(),
        });
    app::update_settings(cx, |settings| settings.audio.microphone = microphone);
}
