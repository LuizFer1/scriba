//! Os painéis laterais de conhecimento e o bloco `query`. Cada painel se
//! registra por conta própria, pela mesma porta que qualquer outra vista
//! ([`crate::workspace::panels`]).

pub mod backlinks;
pub mod outgoing;
pub(crate) mod outline;
pub mod query_blocks;
pub(crate) mod search;
pub(crate) mod tags;
