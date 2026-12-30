//! A API dos plugins da comunidade, versão 1.0.
//!
//! Um plugin é um tipo que implementa [`Plugin`], entregue ao Scriba por
//! [`plugin!`]:
//!
//! ```
//! use scriba_plugin_api::{Block, Content, Context, Plugin, Result, plugin};
//!
//! #[derive(Default)]
//! struct Counter;
//!
//! impl Plugin for Counter {
//!     fn block(&mut self, block: &Block, _: &Context) -> Result<Content> {
//!         let words = block.body.split_whitespace().count();
//!         Ok(Content::text(format!("{words} palavras")))
//!     }
//! }
//!
//! plugin!(Counter);
//! ```
//!
//! O que o plugin pede ao Scriba está em [`notes`], [`store`], [`app`] e
//! [`http`]. O que não está no manifesto dele, ou que a pessoa não permitiu,
//! devolve [`ErrorKind::Denied`].
//!
//! A 1.x só cresce: campos e mensagens novos não quebram um plugin antigo.

mod content;
mod message;
mod plugin;
mod request;
#[doc(hidden)]
pub mod runtime;
pub mod testing;

pub use content::{Choice, Content, Item, Part, TextStyle};
pub use message::{Block, Call, Context, Event, Message, Panel, Reply, Source, Theme};
pub use plugin::{Plugin, answer};
pub use request::{
    Answer, Error, ErrorKind, Method, Now, Request, Response, Result, app, http, notes, store,
};

/// A versão desta API, a que o manifesto cita em `api`.
pub const API: &str = "1.0";
