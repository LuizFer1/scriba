//! O relógio local: a hora de agora e quanto falta para o dia virar.

use std::time::Duration;

use jiff::civil::DateTime;

pub fn now() -> DateTime {
    jiff::Zoned::now().datetime()
}

/// Quanto falta para o dia virar, com um segundo de folga.
pub fn until_tomorrow(now: &jiff::Zoned) -> Duration {
    let tomorrow = now
        .date()
        .tomorrow()
        .and_then(|date| date.to_zoned(now.time_zone().clone()));
    match tomorrow {
        Ok(tomorrow) => now.duration_until(&tomorrow).unsigned_abs() + Duration::from_secs(1),
        Err(_) => Duration::from_secs(3600),
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use jiff::civil::datetime;

    use super::until_tomorrow;

    #[test]
    fn the_day_turns_a_second_after_midnight() {
        let when = datetime(2026, 3, 7, 23, 59, 30, 0).in_tz("UTC").unwrap();
        assert_eq!(until_tomorrow(&when).as_secs(), 31);
    }
}
