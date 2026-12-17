//! Tarefas em Markdown (D15, D31, D44): leitura, edição de linha, recorrência,
//! consultas do painel e grafo de dependências.
//!
//! Nada aqui faz E/S. As edições são devolvidas como texto ([`LineEdit`]) e
//! quem chama grava o arquivo. Linhas que o usuário não mexeu nunca mudam.

mod append;
mod block_query;
mod graph;
mod model;
mod parse;
mod query;
mod recurrence;
mod syntax;
mod write;

pub use append::append_task;
pub use block_query::{BlockWarning, Condition, DueCmp, TaskBlock, parse_block, select_block};
pub use graph::{
    Dangling, DuplicateId, Edge, EdgeKind, Graph, add_dependency, build_graph, remove_dependency,
};
pub use model::{
    FieldKey, Fields, Format, LineEdit, OnCompletion, Priority, Status, Task, TaskError,
    apply_edits,
};
pub use parse::parse_note;
pub use query::{
    DateBucket, Filter, Group, GroupBy, GroupKey, Query, bucket, group, select, sort_tasks,
};
pub use recurrence::{Recurrence, Rule};
pub use write::{
    FieldEdit, StatusChange, new_id, set_description, set_fields, set_status, toggle_status,
};
