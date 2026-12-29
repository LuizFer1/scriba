//! Notas de áudio: grava o microfone e, numa reunião, também o som do computador
//! para um WAV temporário, que sobrevive a uma queda, e depois o compacta em
//! FLAC. Toca um áudio de cada vez, em qualquer velocidade. Na nota, um áudio embutido vira um tocador; o que se
//! grava pelo app entra na nota em foco.

mod blocks;
mod computer;
pub mod flac;
mod input;
mod labels;
mod live;
mod mix;
mod mono;
mod notices;
mod output;
pub mod pending;
mod player;
mod recorder;
mod recover;
mod resample;
mod screens;
mod service;
mod settings;
mod sources;
mod speeches;
mod status;
mod stretch;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod transcribe;
mod view;
mod volume;
mod watch;
mod wav;

pub use blocks::{install, use_system_devices};
pub use computer::ComputerSound;
pub use input::{Device, Input, InputError, Microphone, Stream};
pub use mix::ALL_OUTPUTS;
pub use output::{Output, Sink, Speakers};
pub use player::{PlayError, Playback, Player, duration};
pub use recorder::{Missing, RecordError, Recorder, Status};
pub use screens::tell;
pub use service::install_inputs;
pub use settings::DEVICES_CHECK;
pub use sources::Source;
pub use transcribe::install_transcriber;

use gpui_kit::assets::IconName;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::{Handler, register_command};
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar};
use scriba_shell::views::runtime::{Service, register_service};

use transcribe::Desk;

pub const PLUGIN: Plugin = Plugin {
    id: "audio",
    profile: Profile::Notes,
    locales: Locales {
        pt_br: include_str!("../locales/pt-BR.json"),
        en: include_str!("../locales/en.json"),
    },
    register,
    about: Some(About {
        icon: IconName::Mic,
        group: Group::Notes,
        order: 9,
        brings: match BRINGS.split_last() {
            Some((_, anywhere)) if !service::MEETINGS => anywhere,
            _ => BRINGS,
        },
        with: &[],
    }),
    needs: &[],
    ask: Some(service::ask_before_off),
    arrives_off: true,
};

/// O último só existe onde se gravam reuniões.
const BRINGS: &[Brings] = &[
    Brings {
        icon: IconName::Terminal,
        key: "plugin.audio.record",
        command: Some("audio.record"),
    },
    Brings {
        icon: IconName::Play,
        key: "plugin.audio.player",
        command: None,
    },
    Brings {
        icon: IconName::Captions,
        key: "plugin.audio.transcribe",
        command: Some("audio.transcribe"),
    },
    Brings {
        icon: IconName::PanelBottom,
        key: "plugin.audio.status",
        command: None,
    },
    Brings {
        icon: IconName::Users,
        key: "plugin.audio.record_meeting",
        command: Some("audio.record_meeting"),
    },
];

fn register(cx: &mut Registrar) {
    blocks::register(cx);
    status::register(cx);
    screens::register(cx);
    settings::register(cx);
    let service = Service {
        start: |cx| Desk::start(screens::tell, cx),
        vault_changed: recover::vault_changed,
        leaving: service::leaving,
        exiting: |cx| {
            Desk::close(cx);
            None
        },
        ask_exit: screens::before_exit,
        off: Desk::close,
        moved: Desk::moved,
        ..Service::IDLE
    };
    register_service(cx, service);
    live::register(cx);
    notices::register(cx);
    let mut commands: Vec<(&str, &str, Handler)> = vec![
        ("audio.record", "cmd.audio_record", service::record),
        ("audio.pause", "cmd.audio_pause", service::pause),
        (
            "audio.transcribe",
            "cmd.audio_transcribe",
            screens::transcribe_at_cursor,
        ),
        (
            "audio.change_speaker",
            "cmd.audio_change_speaker",
            screens::change_speaker,
        ),
    ];
    if service::MEETINGS {
        let title = "cmd.audio_record_meeting";
        commands.push(("audio.record_meeting", title, service::record_meeting));
    }
    for (id, title, run) in commands {
        let mut command = Command::new(id, title, &[], run);
        command.group = Some("editor");
        register_command(cx, command);
    }
}

#[cfg(test)]
mod tests;
