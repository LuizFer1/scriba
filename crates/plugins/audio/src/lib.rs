//! Notas de áudio: grava o microfone para um WAV temporário, que sobrevive a
//! uma queda, e depois o compacta em FLAC. Toca um áudio de cada vez, em
//! qualquer velocidade. Na nota, um áudio embutido vira um tocador.

mod blocks;
pub mod flac;
mod input;
mod output;
pub mod pending;
mod player;
mod recorder;
mod resample;
mod stretch;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
mod view;
mod wav;

pub use blocks::{install, use_system_devices};
pub use input::{Input, InputError, Microphone, Stream};
pub use output::{Output, Sink, Speakers};
pub use player::{PlayError, Playback, Player, duration};
pub use recorder::{RecordError, Recorder, Status};

use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{Plugin, Profile};

pub const PLUGIN: Plugin = Plugin {
    id: "audio",
    profile: Profile::Notes,
    locales: Locales {
        pt_br: include_str!("../locales/pt-BR.json"),
        en: include_str!("../locales/en.json"),
    },
    register: blocks::register,
    about: None,
    needs: &[],
    ask: None,
    arrives_off: true,
};

#[cfg(test)]
mod tests;
