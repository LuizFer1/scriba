//! Arquivos `.base` (Bases): leitura do YAML e modelo da base.
//!
//! Só este módulo usa a crate de YAML. O frontmatter das notas segue em
//! [`crate::frontmatter`].

mod expr;
mod model;
mod parse;

#[cfg(test)]
mod expr_tests;
#[cfg(test)]
mod parse_tests;

pub use expr::{CmpOp, Expr, ExprError, parse_expr};
pub use model::{Base, Direction, Filter, GroupBy, PropertyRef, SortKey, View, ViewKind};
pub use parse::{BaseError, parse};
