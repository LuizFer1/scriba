//! Camada de tempo do Scriba: registro de sessões, pomodoro, timers, eventos,
//! alarmes, relatórios e calendário.
//!
//! Nada aqui lê o relógio nem o fuso do sistema: o instante atual e o fuso são
//! sempre parâmetros, fornecidos pela interface.

use std::fmt;

use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, Zoned, civil};

pub mod alarms;
pub mod calendar;
mod daily;
pub mod events;
pub mod pomodoro;
pub mod reports;
mod state;
pub mod timelog;
pub mod timers;

pub use daily::{DailyError, DailyPlan, daily_note, daily_path, expand, format_date};

/// Erro da camada de tempo. A interface é quem traduz para o usuário.
#[derive(Debug)]
pub enum TimeError {
    Io(std::io::Error),
    /// Valor que não pode ser gravado sem quebrar o formato.
    InvalidField(&'static str),
    /// Chave obrigatória ausente num arquivo.
    MissingKey(&'static str),
    /// Chave presente com um valor que não foi entendido.
    InvalidValue(&'static str),
    /// Estado salvo ilegível.
    InvalidState,
    /// Data ou instante fora do intervalo suportado.
    OutOfRange,
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "io: {error}"),
            Self::InvalidField(field) => write!(f, "invalid field: {field}"),
            Self::MissingKey(key) => write!(f, "missing key: {key}"),
            Self::InvalidValue(key) => write!(f, "invalid value: {key}"),
            Self::InvalidState => f.write_str("invalid saved state"),
            Self::OutOfRange => f.write_str("date out of range"),
        }
    }
}

impl std::error::Error for TimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for TimeError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Instante com precisão de segundos e o deslocamento em que foi registrado,
/// no formato `2026-12-09T14:00:00-03:00`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    timestamp: Timestamp,
    offset: Offset,
}

impl Stamp {
    pub fn new(timestamp: Timestamp, offset: Offset) -> Self {
        let timestamp = Timestamp::from_second(timestamp.as_second()).unwrap_or(timestamp);
        Self { timestamp, offset }
    }

    pub fn from_zoned(zoned: &Zoned) -> Self {
        Self::new(zoned.timestamp(), zoned.offset())
    }

    /// O instante com o deslocamento que vale nele no fuso dado.
    pub fn at(timestamp: Timestamp, tz: &TimeZone) -> Self {
        Self::new(timestamp, tz.to_offset(timestamp))
    }

    pub fn parse(text: &str) -> Option<Self> {
        let utc;
        let text = match text.strip_suffix('Z') {
            Some(head) => {
                utc = format!("{head}+00:00");
                utc.as_str()
            }
            None => text,
        };
        let parsed = jiff::fmt::strtime::parse("%Y-%m-%dT%H:%M:%S%:z", text).ok()?;
        let offset = parsed.offset()?;
        Some(Self::new(parsed.to_timestamp().ok()?, offset))
    }

    pub fn timestamp(self) -> Timestamp {
        self.timestamp
    }

    pub fn offset(self) -> Offset {
        self.offset
    }

    /// Data e hora de parede no deslocamento registrado.
    pub fn datetime(self) -> civil::DateTime {
        self.offset.to_datetime(self.timestamp)
    }

    /// Segundos decorridos desde `earlier` (negativo se `earlier` for depois).
    pub fn seconds_since(self, earlier: Stamp) -> i64 {
        self.timestamp.as_second() - earlier.timestamp.as_second()
    }
}

impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let offset = self.offset.seconds();
        let sign = if offset < 0 { '-' } else { '+' };
        let offset = offset.unsigned_abs();
        write!(
            f,
            "{}{sign}{:02}:{:02}",
            self.datetime().strftime("%Y-%m-%dT%H:%M:%S"),
            offset / 3600,
            offset / 60 % 60
        )?;
        if !offset.is_multiple_of(60) {
            write!(f, ":{:02}", offset % 60)?;
        }
        Ok(())
    }
}
