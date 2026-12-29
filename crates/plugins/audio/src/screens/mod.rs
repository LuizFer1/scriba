//! A transcrição na interface: a seção das configurações, o rodapé do tocador,
//! as perguntas, os avisos e a barra de status. Quem baixa, põe na fila e
//! escreve na nota é [`crate::transcribe`].

mod ask;
mod footer;
mod notices;
mod parts;
mod separate;
mod settings;
mod status;
mod texts;

pub(crate) use ask::{Spot, before_exit, before_off, transcribe, transcribe_at_cursor};
pub(crate) use footer::footer;
pub use notices::tell;
pub(crate) use settings::section;
pub(crate) use status::register;
