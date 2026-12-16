//! Leitura do corpo de um bloco `query`: o que a busca entende segue para
//! ela, e os operadores só do Obsidian viram aviso.

use super::fold::fold;
use super::query::{Token, tokens};

/// Operadores do Obsidian que a busca não tem, sempre com `:` no fim.
const UNSUPPORTED: [&str; 10] = [
    "file:",
    "line:",
    "section:",
    "block:",
    "content:",
    "task:",
    "task-todo:",
    "task-done:",
    "match-case:",
    "ignore-case:",
];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct BlockQuery {
    /// A consulta limpa, pronta para [`super::SearchIndex::search`].
    pub query: String,
    /// Um aviso por token descartado.
    pub warnings: Vec<String>,
}

/// Entre aspas o token é texto; `-` antes do operador também o nega.
fn is_unsupported(token: &Token) -> bool {
    let text = fold(&token.text);
    let unquoted = |len: usize| token.quoted_at.is_none_or(|at| at >= len);
    let body = text.strip_prefix('-').unwrap_or(&text);
    let skipped = text.len() - body.len();
    UNSUPPORTED
        .iter()
        .any(|op| body.starts_with(op) && unquoted(skipped + op.len()))
        || (token.quoted_at.is_none()
            && (token.text == "OR"
                || (body.len() > 1 && body.starts_with('/') && body.ends_with('/'))))
}

pub fn block_query(body: &str) -> BlockQuery {
    let mut block = BlockQuery::default();
    let mut kept = Vec::new();
    for token in tokens(body) {
        if is_unsupported(&token) {
            block
                .warnings
                .push(format!("operador não suportado: {}", token.raw));
        } else {
            kept.push(token.raw);
        }
    }
    block.query = kept.join(" ");
    block
}
