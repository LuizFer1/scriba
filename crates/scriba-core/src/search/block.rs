//! Leitura do corpo de um bloco `query`: o que a busca entende segue para
//! ela, e os operadores só do Obsidian viram aviso.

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
    /// Os tokens descartados, como foram escritos, um por operador ou regex.
    /// Quem mostra o aviso formata a mensagem na língua do usuário.
    pub warnings: Vec<String>,
}

/// O token sem o `-` de exclusão, quando não está entre aspas; `None` se o
/// token é texto entre aspas e, portanto, nunca é operador.
fn unquoted_body<'a>(token: &'a Token) -> Option<&'a str> {
    let body = token.text.strip_prefix('-').unwrap_or(&token.text);
    let skipped = token.text.len() - body.len();
    token
        .quoted_at
        .is_none_or(|at| at >= skipped)
        .then_some(body)
}

/// `file:`, `task-todo:` etc., sem diferenciar maiúsculas; aspas depois do
/// operador (`file:"a b"`) não o salvam.
fn is_operator(token: &Token) -> bool {
    let Some(body) = unquoted_body(token) else {
        return false;
    };
    let skipped = token.text.len() - body.len();
    UNSUPPORTED.iter().any(|op| {
        body.get(..op.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(op))
            && token.quoted_at.is_none_or(|at| at >= skipped + op.len())
    })
}

/// O operador `OR` em maiúsculas; `or` minúsculo é só uma palavra.
fn is_or(token: &Token) -> bool {
    token.quoted_at.is_none() && token.text == "OR"
}

/// Começo de uma expressão `/…/`, com ou sem `-`.
fn starts_regex(token: &Token) -> bool {
    token.quoted_at.is_none() && token.text.trim_start_matches('-').starts_with('/')
}

/// Lê o corpo de um bloco `query`: junta as linhas, separa o que a busca
/// entende (devolvido em `query`) dos operadores só do Obsidian (em `warnings`).
pub fn block_query(body: &str) -> BlockQuery {
    let mut block = BlockQuery::default();
    let mut kept = Vec::new();
    let mut tokens = tokens(body);
    while let Some(token) = tokens.next() {
        if starts_regex(&token) {
            let mut span = vec![token.raw];
            let mut closed = token.text.len() > 1 && token.text.ends_with('/');
            // Uma regex com espaços vira vários tokens; engole até o `/` final.
            while !closed {
                let Some(next) = tokens.next() else { break };
                closed = next.text.ends_with('/');
                span.push(next.raw);
            }
            block.warnings.push(span.join(" "));
        } else if is_operator(&token) || is_or(&token) {
            block.warnings.push(token.raw.to_owned());
        } else {
            kept.push(token.raw);
        }
    }
    block.query = kept.join(" ");
    block
}
