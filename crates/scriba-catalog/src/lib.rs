//! O lado de quem publica o catálogo de plugins da comunidade. Roda no CI do
//! repositório `scriba-plugins`; o Scriba só lê o que sai daqui.
//!
//! O estado é o próprio índice publicado: cada entrada diz de que commit veio, e
//! só o que mudou é compilado de novo.

mod index;
mod listing;

pub use index::{Draft, Next, sign};
pub use listing::{Listing, Listings};
