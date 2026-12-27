//! Registro de tempo em texto dentro do vault (D16): um arquivo por mês em
//! `.scriba/time/AAAA-MM.md`, uma sessão por linha, só acrescentado.
//!
//! # Gramática de uma sessão
//!
//! ```text
//! sessão  = "- " instante " → " instante *( " | " campo ) [ " | note:: " caminho ]
//! instante = AAAA-MM-DD "T" HH:MM:SS ( "+" | "-" ) HH:MM      ; "Z" também é lido
//! campo   = chave ":: " valor                                  ; sem "|" nem quebra de linha
//! caminho = qualquer texto até o fim da linha                  ; pode conter "|"
//! ```
//!
//! Chaves conhecidas, nesta ordem na escrita: `task` (id da tarefa), `kind`
//! (`manual`, `stopwatch` ou `pomodoro`; ausente = `manual`) e `completed`
//! (só em pomodoro: `true` no trecho que completou o foco, `false` nos trechos
//! encerrados por pausa ou interrupção). Outras chaves são preservadas.
//! `note` é sempre o último campo.
//!
//! ```text
//! - 2026-12-09T14:00:00-03:00 → 2026-12-09T14:25:00-03:00 | task:: abc123 | kind:: pomodoro | completed:: true | note:: Projetos/Plano.md
//! ```
//!
//! Qualquer outra linha (título, anotação, linha quebrada, fim antes do início)
//! é ignorada na leitura e permanece no arquivo.
//!
//! O arquivo do mês é escolhido pela data de início, no deslocamento gravado.
//! Sessões que cruzam a meia-noite ou o mês continuam numa linha só; a divisão
//! por dia ([`split_by_day`]) é feita apenas para relatórios.
//!
//! # Correção e inclusão manual
//!
//! [`LogFile::replace_session`] troca a linha exata de uma sessão e mantém o
//! resto do arquivo byte a byte. Uma correção que mudaria o mês de início é
//! recusada (`InvalidValue("month")`): mover a linha exigiria gravar dois
//! arquivos sem garantia de atomicidade; a interface apaga e inclui de novo.
//! [`add_session`] inclui uma sessão `manual` no arquivo do mês dela.
//!
//! # Sessão em andamento
//!
//! Fica em `.scriba/time/running` ([`RunningSession`]), com `…` no lugar do fim
//! e um campo `alive` que a interface atualiza periodicamente. Ao reabrir o
//! app, a interface decide: continuar, encerrar em `last_alive`
//! ([`RunningSession::close`]) ou descartar ([`clear_running`]). Nunca encerrar
//! no instante atual sem perguntar, pois o tempo com o app fechado contaria.

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use scriba_core::vault::path_inside;

use super::{Stamp, TimeError};

const ARROW: &str = " → ";
const SEPARATOR: &str = " | ";
const OPEN_END: &str = "…";

/// Origem de uma sessão.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Manual,
    Stopwatch,
    Pomodoro,
    /// Valor escrito à mão ou por versão futura.
    Other(String),
}

impl Kind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Manual => "manual",
            Self::Stopwatch => "stopwatch",
            Self::Pomodoro => "pomodoro",
            Self::Other(other) => other,
        }
    }

    fn from_value(value: &str) -> Self {
        match value {
            "" | "manual" => Self::Manual,
            "stopwatch" => Self::Stopwatch,
            "pomodoro" => Self::Pomodoro,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// Uma sessão encerrada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub start: Stamp,
    pub end: Stamp,
    pub task: Option<String>,
    pub kind: Kind,
    /// Só em pomodoro: se este trecho completou o foco.
    pub completed: Option<bool>,
    /// Campos desconhecidos, na ordem em que aparecem.
    pub extra: Vec<(String, String)>,
    /// Caminho da nota, relativo ao vault.
    pub note: Option<String>,
}

impl Session {
    pub fn new(start: Stamp, end: Stamp) -> Self {
        Self {
            start,
            end,
            task: None,
            kind: Kind::Manual,
            completed: None,
            extra: Vec::new(),
            note: None,
        }
    }

    pub fn seconds(&self) -> i64 {
        self.end.seconds_since(self.start).max(0)
    }

    /// A linha da sessão, sem quebra de linha.
    pub fn format_line(&self) -> Result<String, TimeError> {
        let mut line = format!("- {}{ARROW}{}", self.start, self.end);
        self.push_fields(&mut line)?;
        Ok(line)
    }

    /// `None` quando a linha não é uma sessão.
    pub fn parse_line(line: &str) -> Option<Self> {
        let (start, end, fields) = split_line(line)?;
        let mut session = Self::new(Stamp::parse(start)?, Stamp::parse(end)?);
        if session.end.seconds_since(session.start) < 0 {
            return None;
        }
        let fields = Fields::parse(fields)?;
        session.task = fields.task;
        session.kind = fields.kind.unwrap_or_default();
        session.completed = fields.completed;
        session.extra = fields.extra;
        session.note = fields.note;
        Some(session)
    }

    fn push_fields(&self, line: &mut String) -> Result<(), TimeError> {
        if let Some(task) = &self.task {
            push_field(line, "task", checked("task", task)?);
        }
        push_field(line, "kind", checked("kind", self.kind.as_str())?);
        if let Some(completed) = self.completed {
            push_field(line, "completed", if completed { "true" } else { "false" });
        }
        for (key, value) in &self.extra {
            if matches!(key.as_str(), "task" | "kind" | "completed" | "note" | "")
                || key.contains(':')
            {
                return Err(TimeError::InvalidField("extra"));
            }
            let value = if value.is_empty() {
                ""
            } else {
                checked("extra", value)?
            };
            push_field(line, checked("extra", key)?, value);
        }
        if let Some(note) = &self.note {
            if note.is_empty() || note.trim() != note || note.contains(['\r', '\n']) {
                return Err(TimeError::InvalidField("note"));
            }
            push_field(line, "note", note);
        }
        Ok(())
    }
}

fn push_field(line: &mut String, key: &str, value: &str) {
    line.push_str(SEPARATOR);
    line.push_str(key);
    line.push_str(":: ");
    line.push_str(value);
}

fn checked<'a>(field: &'static str, value: &'a str) -> Result<&'a str, TimeError> {
    if value.is_empty() || value.trim() != value || value.contains(['|', '\r', '\n']) {
        Err(TimeError::InvalidField(field))
    } else {
        Ok(value)
    }
}

/// Separa `- início → fim | campos`.
fn split_line(line: &str) -> Option<(&str, &str, &str)> {
    let line = line.trim_start_matches('\u{feff}').trim_end();
    let body = line.strip_prefix("- ")?;
    let (head, fields) = body.split_once(SEPARATOR).unwrap_or((body, ""));
    let (start, end) = head.split_once(ARROW)?;
    Some((start.trim(), end.trim(), fields))
}

#[derive(Default)]
struct Fields {
    task: Option<String>,
    kind: Option<Kind>,
    completed: Option<bool>,
    extra: Vec<(String, String)>,
    note: Option<String>,
}

impl Fields {
    fn parse(mut rest: &str) -> Option<Self> {
        let mut fields = Self::default();
        let non_empty = |value: &str| (!value.is_empty()).then(|| value.to_owned());
        while !rest.is_empty() {
            if let Some(note) = rest.strip_prefix("note::") {
                fields.note = non_empty(note.trim());
                break;
            }
            let (field, tail) = rest.split_once(SEPARATOR).unwrap_or((rest, ""));
            rest = tail;
            let (key, value) = field.split_once("::")?;
            let (key, value) = (key.trim(), value.trim());
            match key {
                "task" => fields.task = non_empty(value),
                "kind" => fields.kind = Some(Kind::from_value(value)),
                "completed" => fields.completed = value.parse().ok(),
                _ => fields.extra.push((key.to_owned(), value.to_owned())),
            }
        }
        Some(fields)
    }
}

/// Linha de um arquivo de registro, com a quebra de linha original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub text: String,
    pub eol: &'static str,
    /// `None` para linhas que não são sessões.
    pub session: Option<Session>,
}

/// Um arquivo mensal lido sem perda.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogFile {
    pub lines: Vec<LogLine>,
}

impl LogFile {
    pub fn parse(content: &str) -> Self {
        let lines = content
            .split_inclusive('\n')
            .map(|raw| {
                let (text, eol) = if let Some(text) = raw.strip_suffix("\r\n") {
                    (text, "\r\n")
                } else if let Some(text) = raw.strip_suffix('\n') {
                    (text, "\n")
                } else {
                    (raw, "")
                };
                LogLine {
                    text: text.to_owned(),
                    eol,
                    session: Session::parse_line(text),
                }
            })
            .collect();
        Self { lines }
    }

    /// O conteúdo original, byte a byte.
    pub fn to_text(&self) -> String {
        self.lines
            .iter()
            .flat_map(|line| [line.text.as_str(), line.eol])
            .collect()
    }

    /// Troca a linha da sessão `old` por `new`, mantendo as demais linhas.
    /// Recusa sessão inexistente, fim não posterior ao início e mudança de mês.
    pub fn replace_session(&mut self, old: &Session, new: Session) -> Result<(), TimeError> {
        check_ends_after_start(&new)?;
        if plan_append(old)?.path != plan_append(&new)?.path {
            return Err(TimeError::InvalidValue("month"));
        }
        let text = new.format_line()?;
        let line = self
            .lines
            .iter_mut()
            .find(|line| line.session.as_ref() == Some(old))
            .ok_or(TimeError::InvalidValue("session"))?;
        line.text = text;
        line.session = Some(new);
        Ok(())
    }

    pub fn sessions(&self) -> impl Iterator<Item = &Session> {
        self.lines.iter().filter_map(|line| line.session.as_ref())
    }
}

/// Caminho, relativo ao vault, do arquivo de um mês.
pub fn month_path(year: i16, month: i8) -> PathBuf {
    time_dir().join(format!("{year:04}-{month:02}.md"))
}

/// A pasta do registro de tempo, relativa ao vault.
pub fn time_dir() -> PathBuf {
    Path::new(".scriba").join("time")
}

/// O que acrescentar e onde.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Append {
    /// Relativo à raiz do vault.
    pub path: PathBuf,
    /// A linha, sem quebra: quem grava usa a quebra do arquivo.
    pub line: String,
}

pub fn plan_append(session: &Session) -> Result<Append, TimeError> {
    let date = session.start.datetime().date();
    Ok(Append {
        path: month_path(date.year(), date.month()),
        line: session.format_line()?,
    })
}

/// Acrescenta a sessão ao arquivo do mês, criando pastas se preciso.
/// Devolve o caminho completo do arquivo.
pub fn append_session(vault_root: &Path, session: &Session) -> Result<PathBuf, TimeError> {
    let append = plan_append(session)?;
    let path = path_inside(vault_root, append.path)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let existing = if_exists(fs::read(&path))?.unwrap_or_default();
    let eol = if existing.windows(2).any(|pair| pair == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let lead = if existing.is_empty() || existing.ends_with(b"\n") {
        ""
    } else {
        eol
    };
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    file.write_all(format!("{lead}{}{eol}", append.line).as_bytes())?;
    Ok(path)
}

fn check_ends_after_start(session: &Session) -> Result<(), TimeError> {
    if session.end.seconds_since(session.start) <= 0 {
        return Err(TimeError::InvalidValue("end"));
    }
    Ok(())
}

/// Inclui uma sessão manual (fim depois do início) no arquivo do mês.
pub fn add_session(vault_root: &Path, session: &Session) -> Result<PathBuf, TimeError> {
    check_ends_after_start(session)?;
    let manual = Session {
        kind: Kind::Manual,
        ..session.clone()
    };
    append_session(vault_root, &manual)
}

/// Troca `old` por `new` no arquivo do mês de `old`, de forma atômica (com
/// fsync). Devolve o caminho do arquivo.
pub fn replace_session_in(
    vault_root: &Path,
    old: &Session,
    new: Session,
) -> Result<PathBuf, TimeError> {
    let path = path_inside(vault_root, plan_append(old)?.path)?;
    let bytes = if_exists(fs::read(&path))?.ok_or(TimeError::InvalidValue("session"))?;
    let mut log = LogFile::parse(&String::from_utf8_lossy(&bytes));
    log.replace_session(old, new)?;
    scriba_core::atomic::write_atomic(&path, log.to_text().as_bytes())?;
    Ok(path)
}

fn if_exists<T>(result: io::Result<T>) -> Result<Option<T>, TimeError> {
    match result {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Sessões dos arquivos que podem tocar o intervalo: os meses de `from` a `to`
/// mais um de cada lado, por causa de sessões que cruzam o mês e de diferenças
/// de fuso. Não filtra por data; arquivos ausentes são ignorados.
pub fn read_range(vault_root: &Path, from: Date, to: Date) -> Result<Vec<Session>, TimeError> {
    let index = |date: Date| i32::from(date.year()) * 12 + i32::from(date.month()) - 1;
    let mut sessions = Vec::new();
    for month in index(from) - 1..=index(to) + 1 {
        let year = i16::try_from(month.div_euclid(12)).map_err(|_| TimeError::OutOfRange)?;
        let month = i8::try_from(month.rem_euclid(12) + 1).map_err(|_| TimeError::OutOfRange)?;
        let path = path_inside(vault_root, month_path(year, month));
        if let Some(bytes) = if_exists(path.and_then(fs::read))? {
            let log = LogFile::parse(&String::from_utf8_lossy(&bytes));
            sessions.extend(log.lines.into_iter().filter_map(|line| line.session));
        }
    }
    Ok(sessions)
}

/// Parte de uma sessão que cai num único dia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DaySlice {
    pub date: Date,
    pub start: Timestamp,
    pub end: Timestamp,
}

impl DaySlice {
    pub fn seconds(&self) -> i64 {
        self.end.as_second() - self.start.as_second()
    }
}

/// Divide a sessão nas meias-noites do fuso dado. Os dias de mudança de
/// horário têm a duração real (23 ou 25 horas).
pub fn split_by_day(session: &Session, tz: &TimeZone) -> Vec<DaySlice> {
    let end = session.end.timestamp();
    let mut cursor = session.start.timestamp();
    let mut slices = Vec::new();
    while cursor < end {
        let date = cursor.to_zoned(tz.clone()).date();
        // `to_zoned` numa meia-noite inexistente devolve o início real do dia
        let midnight = date
            .tomorrow()
            .and_then(|next| next.to_zoned(tz.clone()))
            .map(|zoned| zoned.timestamp());
        let stop = match midnight {
            Ok(midnight) if midnight > cursor && midnight < end => midnight,
            _ => end,
        };
        slices.push(DaySlice {
            date,
            start: cursor,
            end: stop,
        });
        cursor = stop;
    }
    slices
}

/// Sessão ainda aberta (cronometragem manual de uma tarefa).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningSession {
    pub start: Stamp,
    /// Último instante em que o app sabidamente estava aberto.
    pub last_alive: Stamp,
    pub task: Option<String>,
    pub kind: Kind,
    pub note: Option<String>,
}

impl RunningSession {
    pub fn start(now: Stamp, task: Option<String>) -> Self {
        Self {
            start: now,
            last_alive: now,
            task,
            kind: Kind::Stopwatch,
            note: None,
        }
    }

    pub fn heartbeat(&mut self, now: Stamp) {
        self.last_alive = now;
    }

    /// A sessão encerrada em `end`; um `end` anterior ao início vale o início.
    pub fn close(&self, end: Stamp) -> Session {
        let end = if end.seconds_since(self.start) < 0 {
            self.start
        } else {
            end
        };
        let mut session = Session::new(self.start, end);
        session.task = self.task.clone();
        session.kind = self.kind.clone();
        session.note = self.note.clone();
        session
    }

    pub fn format(&self) -> Result<String, TimeError> {
        let mut line = format!(
            "- {}{ARROW}{OPEN_END}{SEPARATOR}alive:: {}",
            self.start, self.last_alive
        );
        let session = self.close(self.start);
        session.push_fields(&mut line)?;
        Ok(line)
    }

    pub fn parse(content: &str) -> Option<Self> {
        let (start, end, fields) = split_line(content.trim_end())?;
        if end != OPEN_END {
            return None;
        }
        // `alive` vem em `extra`: não é uma chave de sessão
        let fields = Fields::parse(fields)?;
        let start = Stamp::parse(start)?;
        let alive = fields
            .extra
            .iter()
            .find(|(key, _)| key == "alive")
            .and_then(|(_, value)| Stamp::parse(value));
        Some(Self {
            start,
            last_alive: alive.unwrap_or(start),
            task: fields.task,
            kind: fields.kind.unwrap_or(Kind::Stopwatch),
            note: fields.note,
        })
    }
}

fn running_path(vault_root: &Path) -> io::Result<PathBuf> {
    path_inside(vault_root, time_dir().join("running"))
}

pub fn save_running(vault_root: &Path, running: &RunningSession) -> Result<(), TimeError> {
    let path = running_path(vault_root)?;
    fs::create_dir_all(vault_root.join(time_dir()))?;
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, format!("{}\n", running.format()?))?;
    fs::rename(&temporary, &path)?;
    Ok(())
}

/// `Ok(None)` quando não há sessão aberta. Um arquivo ilegível é erro, para a
/// interface não perder o registro sem avisar.
pub fn load_running(vault_root: &Path) -> Result<Option<RunningSession>, TimeError> {
    match if_exists(running_path(vault_root).and_then(fs::read))? {
        None => Ok(None),
        Some(bytes) => std::str::from_utf8(&bytes)
            .ok()
            .and_then(RunningSession::parse)
            .map(Some)
            .ok_or(TimeError::InvalidState),
    }
}

pub fn clear_running(vault_root: &Path) -> Result<(), TimeError> {
    if_exists(running_path(vault_root).and_then(fs::remove_file)).map(drop)
}

#[cfg(test)]
#[path = "timelog_tests.rs"]
mod tests;
