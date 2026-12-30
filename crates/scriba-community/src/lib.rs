//! Os plugins da comunidade: o motor que os roda isolados, o pacote, as
//! permissões e o catálogo. Não conhece a janela.

pub mod catalog;
pub mod content;
mod engine;
mod gate;
mod link;
mod log;
pub mod manifest;
pub mod package;
mod permission;
mod problem;
pub mod records;
mod store;
pub mod svg;
mod web;
mod worker;

pub use catalog::{Catalog, CatalogError, Entry, Source};
pub use engine::{Engine, Failure, Host, Limits, Stop};
pub use gate::Gate;
pub use link::site;
pub use log::{Line, Log};
pub use manifest::{Manifest, Surroundings};
pub use package::Package;
pub use permission::Permission;
pub use problem::{PackageError, Problem, What};
pub use records::{LoadError, More, Origin, Record, Records};
pub use scriba_plugin_api::API;
pub use store::Store;
pub use web::{Fetch, Net, WebCall};
pub use worker::Worker;
