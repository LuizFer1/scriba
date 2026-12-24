//! Arquivos `.base` (Bases): leitura do YAML e modelo da base.
//!
//! Só este módulo usa a crate de YAML. O frontmatter das notas segue em
//! [`scriba_core::frontmatter`].

mod cell;
mod eval;
mod expr;
mod model;
mod parse;
mod run;
mod sources;
mod summary;

#[cfg(test)]
mod cell_tests;
#[cfg(test)]
mod eval_tests;
#[cfg(test)]
mod expr_tests;
#[cfg(test)]
mod parse_tests;
#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod summary_tests;

pub use cell::write_cell;
pub use eval::{BaseValue, EvalError, FileMeta, Row, eval_filter};
pub use expr::{CmpOp, Expr, ExprError, parse_expr};
pub use model::{Base, Direction, Filter, GroupBy, PropertyRef, SortKey, View, ViewKind};
pub use parse::{BaseError, BaseErrorKind, parse};
pub use run::{Column, ResultRow, ViewResult, run, sort_rows};
pub use sources::sources;
pub use summary::{SummaryKind, SummaryValue, summarize};
