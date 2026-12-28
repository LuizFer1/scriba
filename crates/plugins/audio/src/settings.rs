//! A página "Notas de áudio" das configurações: o microfone que grava e, em
//! [`crate::screens`], a transcrição.

use std::sync::Arc;
use std::time::Duration;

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
use crate::{screens, service};

/// O título da página.
pub(crate) const TITLE: &str = "plugin.audio.title";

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

fn page(_: &Vault, cx: &App) -> Page {
    let row = Row::option("settings.audio.microphone", Some(HELP), microphone_control);
    let mut sections = vec![Section::card("settings.audio.recording", vec![row])];
    sections.extend(screens::section(cx));
    Page::new(TITLE, IconName::Mic, sections)
}

/// De quanto em quanto tempo a página aberta procura um microfone novo.
pub const DEVICES_CHECK: Duration = Duration::from_secs(2);

/// Os microfones ligados; `None` até a primeira resposta. Perguntar ao driver
/// pode demorar, então é fora da interface.
struct Listed {
    devices: Option<Vec<Device>>,
    /// Acaba quando a página sai da tela.
    _follow: Option<Task<()>>,
}

impl Listed {
    fn follow(input: Option<Arc<dyn Input>>, cx: &mut Context<Self>) -> Self {
        let Some(input) = input else {
            return Self {
                devices: Some(Vec::new()),
                _follow: None,
            };
        };
        let follow = cx.spawn(async move |this, cx| {
            loop {
                let input = input.clone();
                let listed = cx.background_executor();
                let devices = listed.spawn(async move { input.devices() }).await;
                let told = this.update(cx, |this, cx| {
                    if this.devices.as_ref() != Some(&devices) {
                        this.devices = Some(devices);
                        cx.notify();
                    }
                });
                if told.is_err() {
                    return;
                }
                cx.background_executor().timer(DEVICES_CHECK).await;
            }
        });
        Self {
            devices: None,
            _follow: Some(follow),
        }
    }
}

fn microphone_control(window: &mut Window, cx: &mut App) -> Div {
    let input = service::input(cx);
    // O estado dura enquanto a linha é desenhada.
    let listed = window.use_keyed_state("audio-microphones", cx, |_, cx| Listed::follow(input, cx));
    let devices = listed.read(cx).devices.as_deref();
    let pinned = app::settings(cx).audio.microphone.as_ref();
    let choices = offered(devices.unwrap_or_default(), pinned);
    let current = pinned.map(|microphone| microphone.id.clone());
    let current = SharedString::from(current.unwrap_or_default());
    let id = "audio-microphone";
    let control = if devices.is_some() {
        let picked = choices.clone();
        let pick = move |id, cx: &mut App| choose(id, &picked, cx);
        parts::select(id, SETTINGS_SELECT, choices, current, pick, cx)
    } else {
        parts::select_waiting(id, SETTINGS_SELECT, &choices, &current, cx)
    };
    div().debug_selector(|| id.to_owned()).child(control)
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
