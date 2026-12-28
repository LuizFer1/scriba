//! Por que um diagrama não foi desenhado.

use merman::{RenderError, TerminalDiagnosticClass};

/// O trecho de um erro de sintaxe tem até este tanto de caracteres.
const EXCERPT: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Empty,
    /// O tipo de diagrama não existe.
    Unknown {
        word: String,
    },
    /// Linha do corpo, a partir de 1, e o trecho.
    Syntax {
        line: usize,
        excerpt: String,
        detail: String,
    },
    TooLarge,
    /// Passou do prazo. O mesmo corpo pode dar certo com a máquina livre.
    TooSlow,
    /// Um recurso que o `merman` não desenha sem `rough-svg`.
    Unsupported,
    Other(String),
}

impl Failure {
    /// `body` é o texto que o `merman` leu, onde os intervalos dele valem.
    pub(crate) fn new(error: RenderError, body: &str) -> Self {
        match error {
            // Só o prazo cancela um desenho.
            RenderError::Cancelled(_) => Self::TooSlow,
            RenderError::ResourceLimitExceeded(_) => Self::TooLarge,
            RenderError::NoDiagram => unknown(body),
            RenderError::Parse(error) => match error.class() {
                TerminalDiagnosticClass::Cancelled => Self::TooSlow,
                TerminalDiagnosticClass::ResourceLimit => Self::TooLarge,
                _ => {
                    let details = error.terminal_diagnostic_details();
                    if details.code.ends_with("no_diagram_detected") {
                        unknown(body)
                    } else if let Some(span) = details.span {
                        syntax(body, span.start, span.end, error.to_string())
                    } else {
                        other(error.to_string())
                    }
                }
            },
            error => other(error.to_string()),
        }
    }
}

fn other(detail: String) -> Failure {
    // Sem `rough-svg`, o `look: handDrawn` pede uma capacidade que falta. A
    // variante é do `merman-render`, que não é dependência nossa.
    if detail.contains("lacks capability") {
        Failure::Unsupported
    } else {
        Failure::Other(detail)
    }
}

fn unknown(body: &str) -> Failure {
    // Só comentários também é um diagrama vazio.
    match first_word(body) {
        Some(word) => Failure::Unknown {
            word: word.to_owned(),
        },
        None => Failure::Empty,
    }
}

/// A primeira palavra do diagrama, depois do cabeçalho e dos comentários.
pub(crate) fn first_word(body: &str) -> Option<&str> {
    let mut lines = body.lines().map(str::trim).filter(|line| !line.is_empty());
    let mut first = lines.next();
    if first == Some("---") {
        lines.by_ref().find(|line| *line == "---");
        first = lines.next();
    }
    while let Some(line) = first.filter(|line| line.starts_with("%%")) {
        // Uma diretiva `%%{…}%%` pode ocupar várias linhas.
        if line.starts_with("%%{") && !line.contains("}%%") {
            lines.by_ref().find(|line| line.contains("}%%"));
        }
        first = lines.next();
    }
    first.and_then(|line| line.split_whitespace().next())
}

fn syntax(body: &str, start: usize, end: usize, detail: String) -> Failure {
    let before = body.get(..start).unwrap_or(body);
    let line = before.matches('\n').count() + 1;
    // O trecho começa no início da palavra: `C{Aprovado?`, não `{Aprovado?`.
    let word = before.rfind(char::is_whitespace).map_or(0, |at| at + 1);
    let span = body.get(word..end).unwrap_or_default();
    let mut excerpt = span.lines().next().unwrap_or_default().trim();
    // No fim do texto não há o que mostrar: vai a linha inteira.
    if excerpt.is_empty() {
        excerpt = body.lines().nth(line - 1).unwrap_or_default().trim();
    }
    Failure::Syntax {
        line,
        excerpt: excerpt.chars().take(EXCERPT).collect(),
        detail,
    }
}
