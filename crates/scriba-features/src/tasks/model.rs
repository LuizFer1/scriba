//! Tipos de dados das tarefas.

use std::fmt;
use std::ops::Range;
use std::path::PathBuf;

use jiff::civil::Date;

/// Estado marcado no checkbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Todo,
    Done,
    Cancelled,
    InProgress,
    /// Qualquer outro caractere, preservado como está.
    Custom(char),
}

impl Status {
    pub fn from_char(c: char) -> Self {
        match c {
            ' ' => Self::Todo,
            'x' | 'X' => Self::Done,
            '-' => Self::Cancelled,
            '/' => Self::InProgress,
            other => Self::Custom(other),
        }
    }

    pub fn to_char(self) -> char {
        match self {
            Self::Todo => ' ',
            Self::Done => 'x',
            Self::Cancelled => '-',
            Self::InProgress => '/',
            Self::Custom(c) => c,
        }
    }

    /// Ainda por fazer: nem concluída nem cancelada.
    pub fn is_open(self) -> bool {
        !matches!(self, Self::Done | Self::Cancelled)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    Lowest,
    Low,
    Medium,
    High,
    Highest,
}

impl Priority {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [
            Self::Lowest,
            Self::Low,
            Self::Medium,
            Self::High,
            Self::Highest,
        ]
        .into_iter()
        .find(|p| p.name().eq_ignore_ascii_case(name))
    }

    /// Nome gravado no arquivo (sempre em inglês, D33).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Lowest => "lowest",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Highest => "highest",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnCompletion {
    Keep,
    Delete,
}

impl OnCompletion {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("keep") {
            Some(Self::Keep)
        } else if name.eq_ignore_ascii_case("delete") {
            Some(Self::Delete)
        } else {
            None
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Delete => "delete",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKey {
    Due,
    Scheduled,
    Start,
    Created,
    Completion,
    Cancelled,
    Repeat,
    Priority,
    Id,
    DependsOn,
    OnCompletion,
}

impl FieldKey {
    pub(crate) const ALL: [Self; 11] = [
        Self::Due,
        Self::Scheduled,
        Self::Start,
        Self::Created,
        Self::Completion,
        Self::Cancelled,
        Self::Repeat,
        Self::Priority,
        Self::Id,
        Self::DependsOn,
        Self::OnCompletion,
    ];

    /// As chaves gravadas no arquivo, para quem precisa reconhecer os campos.
    pub const NAMES: [&'static str; 11] = {
        let mut names = [""; 11];
        let mut at = 0;
        while at < names.len() {
            names[at] = Self::ALL[at].name();
            at += 1;
        }
        names
    };

    /// O campo de um nome escrito, sem diferenciar maiúsculas.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|key| key.name().eq_ignore_ascii_case(name))
    }

    /// Chave gravada no arquivo.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Due => "due",
            Self::Scheduled => "scheduled",
            Self::Start => "start",
            Self::Created => "created",
            Self::Completion => "completion",
            Self::Cancelled => "cancelled",
            Self::Repeat => "repeat",
            Self::Priority => "priority",
            Self::Id => "id",
            Self::DependsOn => "dependsOn",
            Self::OnCompletion => "onCompletion",
        }
    }
}

/// Sintaxe em que os metadados da tarefa foram escritos (D44).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    /// Sem metadados.
    #[default]
    Plain,
    Dataview,
    Emoji,
    Mixed,
}

/// Metadados da tarefa. Com campo repetido, vale o primeiro valor válido.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    pub due: Option<Date>,
    pub scheduled: Option<Date>,
    pub start: Option<Date>,
    pub created: Option<Date>,
    pub completion: Option<Date>,
    pub cancelled: Option<Date>,
    /// Texto da regra, ver [`crate::tasks::Recurrence`].
    pub repeat: Option<String>,
    pub priority: Option<Priority>,
    pub id: Option<String>,
    pub depends_on: Vec<String>,
    pub on_completion: Option<OnCompletion>,
    /// Valores que não deu para interpretar; continuam intactos no arquivo.
    pub invalid: Vec<(FieldKey, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub path: PathBuf,
    /// Número da linha, começando em 1.
    pub line: usize,
    /// Intervalo em bytes da linha inteira, sem a quebra de linha.
    pub range: Range<usize>,
    /// Texto da linha em `range`.
    pub raw: String,
    /// Recuo em colunas, depois dos marcadores de citação (tab alinha em 4).
    pub indent: usize,
    pub quote_depth: usize,
    pub status: Status,
    /// Texto sem os metadados e sem o block-id.
    pub description: String,
    /// Tags da descrição, sem o `#`.
    pub tags: Vec<String>,
    pub fields: Fields,
    pub format: Format,
    pub block_id: Option<String>,
    /// Linha da tarefa mãe na mesma nota.
    pub parent_line: Option<usize>,
    pub heading: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskError {
    /// A linha não é um item com checkbox.
    NotATask,
    /// Texto com quebra de linha.
    InvalidDescription,
    /// Valor que não pode ser gravado no campo.
    InvalidValue(FieldKey),
    /// O arquivo mudou desde que a edição foi calculada.
    Stale,
    UnknownTask,
    SelfDependency,
    WouldCycle,
    /// Mais de uma tarefa usa o mesmo `id`.
    AmbiguousId,
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for TaskError {}

/// Troca de uma linha por outras; sem nenhuma, a linha é removida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineEdit {
    pub path: PathBuf,
    /// Intervalo da linha original, sem a quebra de linha.
    pub range: Range<usize>,
    /// Texto esperado em `range`.
    pub old: String,
    pub new: Vec<String>,
}

impl LineEdit {
    pub fn new(task: &Task, new: Vec<String>) -> Self {
        Self {
            path: task.path.clone(),
            range: task.range.clone(),
            old: task.raw.clone(),
            new,
        }
    }
}

/// Aplica as edições de **uma** nota (o chamador agrupa por `path`). Falha sem
/// mudar nada se alguma linha não for mais a esperada.
pub fn apply_edits(source: &str, edits: &[LineEdit]) -> Result<String, TaskError> {
    let mut ordered: Vec<&LineEdit> = edits.iter().collect();
    ordered.sort_by_key(|e| e.range.start);

    let default_eol = match source.find('\n') {
        Some(i) if source[..i].ends_with('\r') => "\r\n",
        _ => "\n",
    };
    let mut out = String::with_capacity(source.len());
    let mut done = 0;
    for edit in ordered {
        if edit.range.start < done || source.get(edit.range.clone()) != Some(edit.old.as_str()) {
            return Err(TaskError::Stale);
        }
        let before = &source[..edit.range.start];
        let after = &source[edit.range.end..];
        let starts_line = before.is_empty() || before == "\u{feff}" || before.ends_with('\n');
        let eol = if after.starts_with("\r\n") {
            "\r\n"
        } else if after.starts_with('\n') {
            "\n"
        } else if after.is_empty() {
            default_eol
        } else {
            return Err(TaskError::Stale);
        };
        if !starts_line {
            return Err(TaskError::Stale);
        }
        out.push_str(&source[done..edit.range.start]);
        out.push_str(&edit.new.join(eol));
        done = edit.range.end;
        // Apagar a linha leva a quebra junto, sem deixar linha em branco.
        if edit.new.is_empty() && !after.is_empty() {
            done += eol.len();
        }
    }
    out.push_str(&source[done..]);
    Ok(out)
}
