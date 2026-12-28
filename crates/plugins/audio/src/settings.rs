//! A página "Notas de áudio" das configurações: os aparelhos que se gravam e,
//! em [`crate::screens`], a transcrição.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_shell::app;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::settings::{AudioSettings, SoundDevice};
use scriba_shell::settings_page::Vault;
use scriba_shell::settings_page::model::{Page, Row, Section};
use scriba_shell::settings_page::parts;
use scriba_shell::settings_page::registry::{Group, SettingsPage, register_settings_page};
use scriba_shell::theme::metrics::SETTINGS_SELECT;

use crate::input::{Device, Input};
use crate::mix::ALL_OUTPUTS;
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
    let microphone = |window: &mut Window, cx: &mut App| device_control(&MICROPHONE, window, cx);
    let output = |window: &mut Window, cx: &mut App| device_control(&OUTPUT, window, cx);
    let mut rows = vec![Row::option(
        "settings.audio.microphone",
        Some(HELP),
        microphone,
    )];
    if service::MEETINGS {
        let help = Some("settings.audio.output.help");
        rows.push(Row::option("settings.audio.output", help, output));
    }
    let mut sections = vec![Section::card("settings.audio.recording", rows)];
    sections.extend(screens::section(cx));
    Page::new(TITLE, IconName::Mic, sections)
}

/// Um aparelho que se escolhe na página.
struct Choice {
    id: &'static str,
    /// O que vem antes dos aparelhos: o valor e a chave do nome.
    fixed: &'static [(&'static str, &'static str)],
    input: fn(&App) -> Option<Arc<dyn Input>>,
    pinned: fn(&AudioSettings) -> Option<&SoundDevice>,
    pin: fn(&mut AudioSettings, Option<SoundDevice>),
}

/// O aparelho do sistema não tem identificador.
const SYSTEM: (&str, &str) = ("", "settings.audio.microphone.system");

const MICROPHONE: Choice = Choice {
    id: "audio-microphone",
    fixed: &[SYSTEM],
    input: service::microphone,
    pinned: |audio| audio.microphone.as_ref(),
    pin: |audio, device| audio.microphone = device,
};

const OUTPUT: Choice = Choice {
    id: "audio-output",
    fixed: &[SYSTEM, (ALL_OUTPUTS, "settings.audio.output.all")],
    input: service::computer,
    pinned: |audio| audio.output.as_ref(),
    pin: |audio, device| audio.output = device,
};

/// De quanto em quanto tempo a página aberta procura um aparelho novo.
pub const DEVICES_CHECK: Duration = Duration::from_secs(2);

/// Os aparelhos ligados; `None` até a primeira resposta. Perguntar ao driver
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

fn device_control(choice: &'static Choice, window: &mut Window, cx: &mut App) -> Div {
    let input = (choice.input)(cx);
    let id = choice.id;
    let key = SharedString::from(format!("{id}-devices"));
    // O estado dura enquanto a linha é desenhada.
    let listed = window.use_keyed_state(key, cx, |_, cx| Listed::follow(input, cx));
    let devices = listed.read(cx).devices.as_deref();
    let pinned = (choice.pinned)(&app::settings(cx).audio);
    let choices = offered(choice.fixed, devices.unwrap_or_default(), pinned);
    let current = pinned.map(|device| device.id.clone());
    let current = SharedString::from(current.unwrap_or_default());
    let control = if devices.is_some() {
        let picked = choices.clone();
        let pick = move |id: SharedString, cx: &mut App| {
            let device = device_of(&id, &picked);
            app::update_settings(cx, |settings| (choice.pin)(&mut settings.audio, device));
        };
        parts::select(id, SETTINGS_SELECT, choices, current, pick, cx)
    } else {
        parts::select_waiting(id, SETTINGS_SELECT, &choices, &current, cx)
    };
    div().debug_selector(|| id.to_owned()).child(control)
}

/// As de `fixed`, os ligados e o fixado, que segue na lista com o nome guardado
/// enquanto não aparece entre eles.
pub(crate) fn offered(
    fixed: &[(&'static str, &'static str)],
    listed: &[Device],
    pinned: Option<&SoundDevice>,
) -> Vec<(SharedString, SharedString)> {
    let fixed = fixed.iter().map(|(id, key)| ((*id).into(), t(key)));
    let named = |id: &str, name: &str| (id.to_owned().into(), name.to_owned().into());
    let listed = listed.iter().map(|device| named(&device.id, &device.name));
    let mut choices: Vec<(SharedString, SharedString)> = fixed.chain(listed).collect();
    if let Some(pinned) = pinned
        && choices.iter().all(|(id, _)| *id != pinned.id)
    {
        choices.push(named(&pinned.id, &pinned.name));
    }
    choices
}

/// O escolhido; `None`, do texto vazio, é o do sistema.
fn device_of(id: &str, choices: &[(SharedString, SharedString)]) -> Option<SoundDevice> {
    let chosen = |(value, _): &&(SharedString, SharedString)| !value.is_empty() && *value == id;
    let (id, name) = choices.iter().find(chosen)?;
    Some(SoundDevice {
        id: id.to_string(),
        name: name.to_string(),
    })
}
