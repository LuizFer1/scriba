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

/// `file:`, `task-todo:` etc., sem diferenciar maiúsculas; aspas depois do
/// operador (`file:"a b"`) não o salvam.
fn is_operator(token: &Token) -> bool {
    let body = token.text.strip_prefix('-').unwrap_or(&token.text);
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
    let body = token.text.strip_prefix('-').unwrap_or(&token.text);
    let skipped = token.text.len() - body.len();
    body.starts_with('/') && token.quoted_at.is_none_or(|at| at > skipped)
}

/// Lê o corpo de um bloco `query`: junta as linhas, separa o que a busca
/// entende (devolvido em `query`) dos operadores só do Obsidian (em `warnings`).
pub fn block_query(body: &str) -> BlockQuery {
    let mut block = BlockQuery::default();
    let mut kept = Vec::new();
    // Uma regex nunca atravessa linhas: sem `/` final na linha, é só texto.
    for line in body.lines() {
        let toks: Vec<Token> = tokens(line).collect();
        let mut i = 0;
        while i < toks.len() {
            let token = &toks[i];
            let regex_end = starts_regex(token).then(|| {
                let single = token.text.len() > 1 && token.text.ends_with('/');
                // Uma regex com espaços vira vários tokens; vai até o `/` final.
                let close =
                    (!single).then(|| (i + 1..toks.len()).find(|&j| toks[j].text.ends_with('/')));
                if single { Some(i) } else { close.flatten() }
            });
            if let Some(Some(end)) = regex_end {
                let span: Vec<&str> = toks[i..=end].iter().map(|t| t.raw).collect();
                block.warnings.push(span.join(" "));
                i = end;
            } else if is_operator(token) || is_or(token) {
                block.warnings.push(token.raw.to_owned());
            } else {
                kept.push(token.raw);
            }
            i += 1;
        }
    }
    block.query = kept.join(" ");
    block
}
