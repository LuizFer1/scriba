//! Evento como nota com frontmatter (D17, D34) e alarme avulso (D18).
//!
//! ```yaml
//! ---
//! type: event            # ou alarm
//! start: 2026-12-09T10:00
//! end: 2026-12-09T11:00  # opcional; ignorado em alarm
//! allDay: false          # opcional
//! repeat: every 2 weeks until 2027-03-01
//! reminder: [10, 60]     # minutos antes; ou um número
//! location: Sala 2       # opcional
//! ---
//! ```
//!
//! O título é o nome do arquivo. Datas são de parede (sem deslocamento), então
//! "09:00" continua 09:00 depois de uma mudança de horário. `start` só com a
//! data vale como dia inteiro, e em dia inteiro `end` é o último dia incluído.
//!
//! # `repeat`
//!
//! `every day|week|month|year` ou `every N days|weeks|months|years`, com
//! ` until AAAA-MM-DD` opcional (inclusive, comparado com o início de cada
//! ocorrência). `daily`, `weekly`, `monthly` e `yearly` também são lidos.
//! Cada ocorrência é calculada a partir do início original, então um evento no
//! dia 31 cai no último dia dos meses curtos e volta ao 31 depois.

use std::fmt;

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Span, ToSpan, Zoned};

use super::TimeError;
use super::frontmatter::{self, Value};

const MAX_INTERVAL: u32 = 10_000;
const MAX_OCCURRENCES: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Event,
    Alarm,
}

impl EventKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Event => "event",
            Self::Alarm => "alarm",
        }
    }
}

/// Uma data ou uma data com hora, como escrita no arquivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Date(Date),
    /// Precisão de segundos.
    DateTime(DateTime),
}

impl When {
    /// `AAAA-MM-DD` ou `AAAA-MM-DD(T| )HH:MM[:SS]`, sem deslocamento.
    pub fn parse(text: &str) -> Option<Self> {
        let date = Date::strptime("%Y-%m-%d", text.get(..10)?).ok()?;
        if text.len() == 10 {
            return Some(Self::Date(date));
        }
        if !matches!(text.as_bytes()[10], b'T' | b' ') {
            return None;
        }
        let clock = text.get(11..)?;
        let format = match clock.len() {
            5 => "%H:%M",
            8 => "%H:%M:%S",
            _ => return None,
        };
        let time = Time::strptime(format, clock).ok()?;
        Some(Self::DateTime(date.to_datetime(time)))
    }

    pub fn date(self) -> Date {
        match self {
            Self::Date(date) => date,
            Self::DateTime(datetime) => datetime.date(),
        }
    }

    fn datetime(self) -> DateTime {
        match self {
            Self::Date(date) => date.to_datetime(Time::midnight()),
            Self::DateTime(datetime) => datetime,
        }
    }
}

impl fmt::Display for When {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Date(date) => write!(f, "{}", date.strftime("%Y-%m-%d")),
            Self::DateTime(dt) if dt.second() == 0 => {
                write!(f, "{}", dt.strftime("%Y-%m-%dT%H:%M"))
            }
            Self::DateTime(dt) => write!(f, "{}", dt.strftime("%Y-%m-%dT%H:%M:%S")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// Frequência, unidade escrita e apelido.
const FREQUENCIES: [(Frequency, &str, &str); 4] = [
    (Frequency::Daily, "day", "daily"),
    (Frequency::Weekly, "week", "weekly"),
    (Frequency::Monthly, "month", "monthly"),
    (Frequency::Yearly, "year", "yearly"),
];

impl Frequency {
    fn unit(self) -> &'static str {
        match self {
            Self::Daily => "day",
            Self::Weekly => "week",
            Self::Monthly => "month",
            Self::Yearly => "year",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeat {
    pub frequency: Frequency,
    /// De 1 a 10 000.
    pub interval: u32,
    /// Última data em que uma ocorrência pode começar.
    pub until: Option<Date>,
}

impl Repeat {
    pub fn parse(text: &str) -> Option<Self> {
        let lower = text.to_ascii_lowercase();
        let mut words: Vec<&str> = lower.split_whitespace().collect();
        let mut until = None;
        if let [.., "until", date] = words[..] {
            until = Some(Date::strptime("%Y-%m-%d", date).ok()?);
            words.truncate(words.len() - 2);
        }
        let find = |word: &str| {
            FREQUENCIES
                .iter()
                .find(|(_, unit, _)| word == *unit || word.strip_suffix('s') == Some(*unit))
                .map(|&(frequency, _, _)| frequency)
        };
        let (frequency, interval) = match words[..] {
            [alias] => {
                let &(frequency, _, _) = FREQUENCIES.iter().find(|f| f.2 == alias)?;
                (frequency, 1)
            }
            ["every", unit] => (find(unit)?, 1),
            ["every", count, unit] => (find(unit)?, count.parse().ok()?),
            _ => return None,
        };
        (1..=MAX_INTERVAL).contains(&interval).then_some(Self {
            frequency,
            interval,
            until,
        })
    }

    /// A data da ocorrência `index`, contada sempre a partir de `anchor`.
    pub fn nth(&self, anchor: Date, index: i64) -> Option<Date> {
        let amount = index.checked_mul(i64::from(self.interval.max(1)))?;
        let span = match self.frequency {
            Frequency::Daily => Span::new().try_days(amount),
            Frequency::Weekly => Span::new().try_weeks(amount),
            Frequency::Monthly => Span::new().try_months(amount),
            Frequency::Yearly => Span::new().try_years(amount),
        };
        anchor.checked_add(span.ok()?).ok()
    }

    /// Um índice cuja data não passa de `target`, para não percorrer o passado.
    fn index_before(&self, anchor: Date, target: Date) -> i64 {
        let months = |d: Date| i64::from(d.year()) * 12 + i64::from(d.month());
        let days = || {
            anchor
                .until((jiff::Unit::Day, target))
                .map_or(0, |span| i64::from(span.get_days()))
        };
        let steps = match self.frequency {
            Frequency::Daily => days(),
            Frequency::Weekly => days() / 7,
            Frequency::Monthly => months(target) - months(anchor),
            Frequency::Yearly => i64::from(target.year()) - i64::from(anchor.year()),
        };
        (steps / i64::from(self.interval.max(1)) - 1).max(0)
    }
}

impl fmt::Display for Repeat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let unit = self.frequency.unit();
        match self.interval {
            1 => write!(f, "every {unit}")?,
            n => write!(f, "every {n} {unit}s")?,
        }
        if let Some(until) = self.until {
            write!(f, " until {}", until.strftime("%Y-%m-%d"))?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: EventKind,
    pub start: When,
    pub end: Option<When>,
    /// A chave `allDay`; veja também [`Event::is_all_day`].
    pub all_day: bool,
    pub repeat: Option<Repeat>,
    /// Minutos antes do início.
    pub reminders: Vec<u32>,
    pub location: Option<String>,
}

/// Uma ocorrência, em data e hora de parede.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub start: DateTime,
    /// Em dia inteiro, a meia-noite do último dia incluído.
    pub end: Option<DateTime>,
    pub all_day: bool,
}

impl Occurrence {
    pub fn first_date(&self) -> Date {
        self.start.date()
    }

    /// Último dia que a ocorrência ocupa.
    pub fn last_date(&self) -> Date {
        let Some(end) = self.end else {
            return self.start.date();
        };
        // terminar à meia-noite não ocupa o dia seguinte
        if !self.all_day && end > self.start && end.time() == Time::midnight() {
            return end.date().yesterday().unwrap_or(end.date());
        }
        end.date()
    }

    /// Uma hora inexistente avança para depois do salto; uma repetida vale a
    /// primeira vez.
    pub fn start_in(&self, tz: &TimeZone) -> Result<Zoned, TimeError> {
        self.start
            .to_zoned(tz.clone())
            .map_err(|_| TimeError::OutOfRange)
    }

    pub fn end_in(&self, tz: &TimeZone) -> Result<Option<Zoned>, TimeError> {
        let Some(end) = self.end else {
            return Ok(None);
        };
        let end = end
            .to_zoned(tz.clone())
            .map_err(|_| TimeError::OutOfRange)?;
        let start = self.start_in(tz)?;
        Ok(Some(if end < start { start } else { end }))
    }
}

/// Texto de uma chave; presente em formato inesperado é erro.
fn scalar_key(text: &str, key: &'static str) -> Result<Option<String>, TimeError> {
    match frontmatter::get(text, key) {
        None => Ok(None),
        Some(Value::Scalar(value)) => Ok(Some(value)),
        Some(_) => Err(TimeError::InvalidValue(key)),
    }
}

impl Event {
    pub fn new(start: When) -> Self {
        Self {
            kind: EventKind::Event,
            start,
            end: None,
            all_day: false,
            repeat: None,
            reminders: Vec::new(),
            location: None,
        }
    }

    pub fn is_all_day(&self) -> bool {
        self.all_day || matches!(self.start, When::Date(_))
    }

    /// `Ok(None)` se a nota não é evento nem alarme. Um evento com chave
    /// ilegível é erro, com o nome da chave, e a nota fica como está.
    pub fn from_note(text: &str) -> Result<Option<Self>, TimeError> {
        let kind = match frontmatter::get(text, "type") {
            Some(Value::Scalar(kind)) if kind.eq_ignore_ascii_case("event") => EventKind::Event,
            Some(Value::Scalar(kind)) if kind.eq_ignore_ascii_case("alarm") => EventKind::Alarm,
            _ => return Ok(None),
        };
        let start = scalar_key(text, "start")?.ok_or(TimeError::MissingKey("start"))?;
        let mut event = Self::new(When::parse(&start).ok_or(TimeError::InvalidValue("start"))?);
        event.kind = kind;
        event.all_day = match scalar_key(text, "allDay")?.as_deref() {
            None => false,
            Some("true" | "True" | "TRUE") => true,
            Some("false" | "False" | "FALSE") => false,
            Some(_) => return Err(TimeError::InvalidValue("allDay")),
        };
        if kind == EventKind::Event
            && let Some(end) = scalar_key(text, "end")?
        {
            let end = When::parse(&end).ok_or(TimeError::InvalidValue("end"))?;
            let ordered = if event.is_all_day() {
                end.date() >= event.start.date()
            } else {
                matches!(end, When::DateTime(_)) && end.datetime() >= event.start.datetime()
            };
            if !ordered {
                return Err(TimeError::InvalidValue("end"));
            }
            event.end = Some(end);
        }
        if let Some(repeat) = scalar_key(text, "repeat")? {
            event.repeat = Some(Repeat::parse(&repeat).ok_or(TimeError::InvalidValue("repeat"))?);
        }
        let reminders = match frontmatter::get(text, "reminder") {
            None => Vec::new(),
            Some(Value::Scalar(one)) => vec![one],
            Some(Value::List(many)) => many,
            Some(Value::Unsupported) => return Err(TimeError::InvalidValue("reminder")),
        };
        event.reminders = reminders
            .iter()
            .map(|r| r.parse().map_err(|_| TimeError::InvalidValue("reminder")))
            .collect::<Result<_, _>>()?;
        // um `location` que não é texto simples fica como está no arquivo
        event.location = match frontmatter::get(text, "location") {
            Some(Value::Scalar(location)) => Some(location),
            _ => None,
        };
        Ok(Some(event))
    }

    /// A nota com este evento gravado. Só as chaves cujo significado mudou são
    /// reescritas; o corpo e as demais chaves ficam como estão.
    pub fn apply_to(&self, text: &str) -> String {
        let old = Self::from_note(text).ok().flatten();
        let old = old.as_ref();
        let mut out = text.to_owned();
        let mut put = |key: &str, changed: fn(&Self, &Self) -> bool, value: Option<Value>| {
            // sem evento anterior legível, nada é removido
            if old.is_none_or(|old| changed(old, self)) && (value.is_some() || old.is_some()) {
                out = frontmatter::set(&out, key, value.as_ref());
            }
        };
        let scalar = |value: String| Some(Value::Scalar(value));
        put(
            "type",
            |old, new| old.kind != new.kind,
            scalar(self.kind.as_str().to_owned()),
        );
        put(
            "start",
            |old, new| old.start != new.start,
            scalar(self.start.to_string()),
        );
        if self.kind == EventKind::Event {
            put(
                "end",
                |old, new| old.end != new.end,
                self.end.and_then(|end| scalar(end.to_string())),
            );
        }
        // `false` só é escrito para trocar um `true` existente
        let all_day = self.all_day || old.is_some_and(|old| old.all_day);
        put(
            "allDay",
            |old, new| old.all_day != new.all_day,
            all_day.then(|| Value::Scalar(self.all_day.to_string())),
        );
        put(
            "repeat",
            |old, new| old.repeat != new.repeat,
            self.repeat.and_then(|repeat| scalar(repeat.to_string())),
        );
        // lista com um item é escrita como número
        let reminders = match self.reminders.as_slice() {
            [] => None,
            [one] => scalar(one.to_string()),
            many => Some(Value::List(many.iter().map(u32::to_string).collect())),
        };
        put(
            "reminder",
            |old, new| old.reminders != new.reminders,
            reminders,
        );
        put(
            "location",
            |old, new| old.location != new.location,
            self.location.clone().map(Value::Scalar),
        );
        out
    }

    /// Ocorrências em ordem, a partir da primeira que ainda ocupa `from` ou um
    /// dia depois dele.
    pub fn occurrences_from(&self, from: Date) -> impl Iterator<Item = Occurrence> + '_ {
        let all_day = self.is_all_day();
        let start = if all_day {
            When::Date(self.start.date()).datetime()
        } else {
            self.start.datetime()
        };
        let end = self.end.map(|end| {
            if all_day {
                When::Date(end.date()).datetime()
            } else {
                end.datetime()
            }
        });
        let length = end.map(|end| end.duration_since(start));
        let span_days = length.map_or(0, |length| length.as_hours().max(0) / 24 + 1);
        let first = self.repeat.map_or(0, |repeat| {
            let target = from.checked_sub(span_days.days()).unwrap_or(from);
            repeat.index_before(start.date(), target)
        });
        (first..)
            .map_while(move |index| {
                let date = match self.repeat {
                    None => (index == 0).then_some(start.date())?,
                    Some(repeat) => repeat.nth(start.date(), index)?,
                };
                if self.repeat.and_then(|r| r.until).is_some_and(|u| date > u) {
                    return None;
                }
                let start = date.to_datetime(start.time());
                let end = match length {
                    Some(length) => Some(start.checked_add(length).ok()?),
                    None => None,
                };
                Some(Occurrence {
                    start,
                    end,
                    all_day,
                })
            })
            .skip_while(move |occurrence| occurrence.last_date() < from)
    }

    /// Ocorrências que ocupam algum dia de `from` a `to` (no máximo 10 000).
    pub fn occurrences(&self, from: Date, to: Date) -> Vec<Occurrence> {
        self.occurrences_from(from)
            .take_while(|o| o.first_date() <= to)
            .take(MAX_OCCURRENCES)
            .collect()
    }
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;
