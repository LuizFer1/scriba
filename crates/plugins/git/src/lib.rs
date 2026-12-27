//! Git: guardar e sincronizar o vault num repositório do usuário, com o
//! programa `git` instalado no computador.

mod command;
mod conflict;
mod create;
mod diff;
mod error;
mod find;
mod merge;
mod status;
mod sync;
#[cfg(test)]
mod tests;

pub use command::{Git, Limits, Output};
pub use conflict::{Choice, Conflict, Side};
pub use create::{Identity, create};
pub use diff::{Diff, Hunk, Line};
pub use error::{GitError, Operation};
pub use find::{Found, find, has_repository};
pub use status::{ChangeKind, Changed, Status};
pub use sync::{Language, Mode, Step, Stop, Synced};
