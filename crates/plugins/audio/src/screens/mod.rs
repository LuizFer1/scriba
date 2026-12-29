//! A transcrição na interface: a seção das configurações, o rodapé do tocador,
//! as perguntas, os avisos e a barra de status. Quem baixa, põe na fila e
//! escreve na nota é [`crate::transcribe`].

mod ask;
mod change_speaker;
mod footer;
mod names;
mod notices;
mod parts;
mod separate;
mod settings;
mod status;
mod text_edit;
mod texts;

pub(crate) use ask::{Spot, before_exit, before_off, transcribe, transcribe_at_cursor, who_spoke};
pub(crate) use change_speaker::change_speaker;
pub(crate) use footer::footer;
pub use notices::tell;
pub(crate) use settings::section;
pub(crate) use status::register;
