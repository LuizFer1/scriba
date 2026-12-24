//! Datas de parede: o valor escrito nos arquivos e os formatos de data.

use std::fmt;

use jiff::civil::{Date, DateTime, Time};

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

    pub fn datetime(self) -> DateTime {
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

/// Troca `YYYY`, `YY`, `MM`, `DD`, `HH`, `mm` e `ss` por `when`; o resto fica
/// como está.
pub fn format_date(format: &str, when: DateTime) -> String {
    let tokens: [(&str, String); 7] = [
        ("YYYY", format!("{:04}", when.year())),
        ("YY", format!("{:02}", when.year().rem_euclid(100))),
        ("MM", format!("{:02}", when.month())),
        ("DD", format!("{:02}", when.day())),
        ("HH", format!("{:02}", when.hour())),
        ("mm", format!("{:02}", when.minute())),
        ("ss", format!("{:02}", when.second())),
    ];
    let mut out = String::new();
    let mut rest = format;
    while let Some(next) = rest.chars().next() {
        match tokens.iter().find(|(token, _)| rest.starts_with(token)) {
            Some((token, value)) => {
                out.push_str(value);
                rest = &rest[token.len()..];
            }
            None => {
                out.push(next);
                rest = &rest[next.len_utf8()..];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use jiff::civil::datetime;

    use super::*;

    #[test]
    fn date_formats_replace_known_tokens_only() {
        let when = datetime(2026, 3, 7, 9, 5, 2, 0);
        assert_eq!(
            format_date("YYYY-MM-DD HH:mm:ss", when),
            "2026-03-07 09:05:02"
        );
        assert_eq!(format_date("DD.MM.YY ção %Q", when), "07.03.26 ção %Q");
        assert_eq!(format_date("", when), "");
    }
}
