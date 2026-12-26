//! Durações e datas como texto.

use jiff::Zoned;
use jiff::civil::DateTime;

use crate::i18n::tf;

/// `hh:mm:ss`.
pub fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// `mm:ss`, com os minutos passando de 59.
pub fn countdown_clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

/// `2h 05m`, para totais.
pub fn short_duration(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    format!("{}h {:02}m", minutes / 60, minutes % 60)
}

/// A duração dentro de uma frase: `24 min` e, a partir de uma hora, `2h 05m`.
pub fn spoken_duration(seconds: i64) -> String {
    match seconds.max(0) / 60 {
        minutes @ 0..60 => format!("{} min", minutes.max(1)),
        _ => short_duration(seconds),
    }
}

/// Data em linguagem natural: "hoje, 11:18", "amanhã, 09:00" ou o dia completo.
pub fn when_label(at: DateTime, now: &Zoned) -> String {
    natural("time.when", at, now)
}

/// A mesma data numa frase: "ontem às 17:40".
pub fn when_at_label(at: DateTime, now: &Zoned) -> String {
    natural("time.when_at", at, now)
}

fn natural(prefix: &str, at: DateTime, now: &Zoned) -> String {
    let day = match (at.date() - now.date()).get_days() {
        0 => "today",
        1 => "tomorrow",
        -1 => "yesterday",
        _ => "other",
    };
    tf(
        &format!("{prefix}.{day}"),
        &[
            ("day", &format!("{:02}", at.day())),
            ("month", &format!("{:02}", at.month())),
            ("year", &at.year().to_string()),
            ("time", &at.strftime("%H:%M").to_string()),
        ],
    )
    .to_string()
}
