//! Git: guardar e sincronizar o vault num repositório do usuário, com o
//! programa `git` instalado no computador.

mod choices;
mod command;
mod conflict;
mod create;
mod diff;
mod diff_rows;
mod diff_view;
mod error;
mod find;
mod forms;
mod merge;
mod panel;
mod questions;
mod service;
mod settings;
mod status;
mod status_bar;
mod summary;
mod sync;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
#[cfg(test)]
mod tests;
mod undo;
mod warnings;

pub use command::{Git, Limits, Output};
pub use conflict::{Choice, Conflict, Side};
pub use create::{Identity, create};
pub use diff::{Diff, Hunk, Line};
pub use error::{GitError, Operation};
pub use find::{Found, find, has_repository};
pub use service::{
    Finder, GitService, PLUGIN, Repository, authorize, install_git, shared, sync, use_system_git,
};
pub use status::{ChangeKind, Changed, Status};
pub use sync::{Language, Mode, Step, Stop, Synced};
