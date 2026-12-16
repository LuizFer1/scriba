//! Reconhecimento de callouts (`> [!tipo]- Título`) na primeira linha de uma citação.

use std::ops::Range;

/// Grupo de estilo de um callout; os apelidos do Obsidian caem no grupo do nome principal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalloutKind {
    Note,
    Abstract,
    Info,
    Todo,
    Tip,
    Success,
    Question,
    Warning,
    Failure,
    Danger,
    Bug,
    Example,
    Quote,
}

impl CalloutKind {
    /// Os 13 grupos, na ordem do enum.
    pub const ALL: [Self; 13] = [
        Self::Note,
        Self::Abstract,
        Self::Info,
        Self::Todo,
        Self::Tip,
        Self::Success,
        Self::Question,
        Self::Warning,
        Self::Failure,
        Self::Danger,
        Self::Bug,
        Self::Example,
        Self::Quote,
    ];

    /// O nome principal do grupo, em minúsculas.
    pub fn name(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Abstract => "abstract",
            Self::Info => "info",
            Self::Todo => "todo",
            Self::Tip => "tip",
            Self::Success => "success",
            Self::Question => "question",
            Self::Warning => "warning",
            Self::Failure => "failure",
            Self::Danger => "danger",
            Self::Bug => "bug",
            Self::Example => "example",
            Self::Quote => "quote",
        }
    }

    /// Grupo do tipo escrito, sem diferenciar maiúsculas; tipo desconhecido vira `Note`.
    pub fn from_name(name: &str) -> Self {
        match name.to_lowercase().as_str() {
            "abstract" | "summary" | "tldr" => Self::Abstract,
            "info" => Self::Info,
            "todo" => Self::Todo,
            "tip" | "hint" | "important" => Self::Tip,
            "success" | "check" | "done" => Self::Success,
            "question" | "help" | "faq" => Self::Question,
            "warning" | "caution" | "attention" => Self::Warning,
            "failure" | "fail" | "missing" => Self::Failure,
            "danger" | "error" => Self::Danger,
            "bug" => Self::Bug,
            "example" => Self::Example,
            "quote" | "cite" => Self::Quote,
            _ => Self::Note,
        }
    }
}

/// Estado inicial do callout: `-` nasce recolhido; `+` ou nada, aberto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalloutFold {
    Open,
    Closed,
}

/// Cabeçalho de um callout; os intervalos são em bytes da linha recebida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalloutHeader {
    pub kind: CalloutKind,
    pub fold: CalloutFold,
    /// Texto do título, sem espaços nas pontas (vazio quando não há título).
    pub title: Range<usize>,
    /// De `[!` até o `-` ou `+` opcional, inclusive.
    pub marker: Range<usize>,
}

/// Lê a linha como cabeçalho de callout: `>` (um ou mais, aninhados), `[!tipo]`,
/// `-` ou `+` opcional e título opcional.
pub fn parse_header(line: &str) -> Option<CalloutHeader> {
    let after_quotes = line.trim_start_matches([' ', '>']);
    let start = line.len() - after_quotes.len();
    if !line[..start].contains('>') {
        return None;
    }
    let name_and_rest = after_quotes.strip_prefix("[!")?;
    let name_len = name_and_rest.find(']')?;
    let name = &name_and_rest[..name_len];
    if name.is_empty() || name.contains(char::is_whitespace) {
        return None;
    }
    let mut end = start + 2 + name_len + 1;
    let fold = match line[end..].chars().next() {
        Some('-') => CalloutFold::Closed,
        _ => CalloutFold::Open,
    };
    if line[end..].starts_with(['-', '+']) {
        end += 1;
    }
    let rest = &line[end..];
    let title_start = end + (rest.len() - rest.trim_start().len());
    let title_end = title_start.max(end + rest.trim_end().len());
    Some(CalloutHeader {
        kind: CalloutKind::from_name(name),
        fold,
        title: title_start..title_end,
        marker: start..end,
    })
}
