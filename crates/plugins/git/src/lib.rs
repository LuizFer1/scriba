//! Git: guardar e sincronizar o vault num repositório do usuário, com o
//! programa `git` instalado no computador.

mod command;
mod error;
mod find;
#[cfg(test)]
mod tests;

pub use command::{Git, Limits, Output};
pub use error::{GitError, Operation};
pub use find::{Found, find, has_repository};
