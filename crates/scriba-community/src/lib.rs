//! Os plugins da comunidade: o motor que os roda isolados, o pacote, as
//! permissões e o catálogo. Não conhece a janela.

mod engine;

pub use engine::{Engine, Failure, Host, Limits, Stop};
