//! Regras de recorrência (D34): subconjunto das do Obsidian Tasks.

use jiff::Span;
use jiff::civil::{Date, Weekday};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    Days(u32),
    Weeks(u32),
    Months(u32),
    Years(u32),
    /// Segunda a sexta.
    Weekdays,
    WeeklyOn(Vec<Weekday>),
    /// Dia do mês; meses curtos usam o último dia.
    MonthlyOn(u8),
    /// A cada tantos meses, no dia dado; meses curtos usam o último dia.
    MonthsOn {
        every: u32,
        day: u8,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recurrence {
    pub rule: Rule,
    /// A próxima data conta a partir da conclusão, não da data anterior.
    pub when_done: bool,
}

fn weekday(name: &str) -> Option<Weekday> {
    Some(match name {
        "monday" => Weekday::Monday,
        "tuesday" => Weekday::Tuesday,
        "wednesday" => Weekday::Wednesday,
        "thursday" => Weekday::Thursday,
        "friday" => Weekday::Friday,
        "saturday" => Weekday::Saturday,
        "sunday" => Weekday::Sunday,
        _ => return None,
    })
}

fn ordinal_day(word: &str) -> Option<u8> {
    let number = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|suffix| word.strip_suffix(suffix))?;
    number.parse().ok().filter(|day| (1..=31).contains(day))
}

impl Recurrence {
    /// `None` quando a regra não é suportada.
    pub fn parse(text: &str) -> Option<Self> {
        let lower = text.to_ascii_lowercase().replace(',', " ");
        let mut words: Vec<&str> = lower.split_whitespace().collect();
        let when_done = words.ends_with(&["when", "done"]);
        if when_done {
            words.truncate(words.len() - 2);
        }
        let rule = match words.as_slice() {
            ["every", "day"] => Rule::Days(1),
            ["every", "week"] => Rule::Weeks(1),
            ["every", "month"] => Rule::Months(1),
            ["every", "year"] => Rule::Years(1),
            ["every", "weekday"] => Rule::Weekdays,
            ["every", "week", "on", names @ ..] if !names.is_empty() => Rule::WeeklyOn(
                names
                    .iter()
                    .filter(|&&n| n != "and")
                    .map(|n| weekday(n))
                    .collect::<Option<Vec<_>>>()
                    .filter(|days| !days.is_empty())?,
            ),
            ["every", "month", "on", "the", day] => Rule::MonthlyOn(ordinal_day(day)?),
            ["every", count, "month" | "months", "on", "the", day] => Rule::MonthsOn {
                every: count.parse().ok().filter(|&n| n > 0)?,
                day: ordinal_day(day)?,
            },
            ["every", count, unit] => {
                let count: u32 = count.parse().ok().filter(|&n| n > 0)?;
                match *unit {
                    "day" | "days" => Rule::Days(count),
                    "week" | "weeks" => Rule::Weeks(count),
                    "month" | "months" => Rule::Months(count),
                    "year" | "years" => Rule::Years(count),
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(Self { rule, when_done })
    }

    /// Primeira ocorrência depois de `from`. `None` se sair do calendário.
    pub fn next_date(&self, from: Date) -> Option<Date> {
        let add = |span: Result<Span, jiff::Error>| from.checked_add(span.ok()?).ok();
        match &self.rule {
            Rule::Days(n) => add(Span::new().try_days(i64::from(*n))),
            Rule::Weeks(n) => add(Span::new().try_weeks(i64::from(*n))),
            Rule::Months(n) => add(Span::new().try_months(i64::from(*n))),
            Rule::Years(n) => add(Span::new().try_years(i64::from(*n))),
            Rule::Weekdays => next_matching(from, |day| {
                !matches!(day, Weekday::Saturday | Weekday::Sunday)
            }),
            Rule::WeeklyOn(days) => next_matching(from, |day| days.contains(&day)),
            Rule::MonthlyOn(day) => {
                let this = on_day(from, *day)?;
                if this > from {
                    return Some(this);
                }
                on_day(from.last_of_month().tomorrow().ok()?, *day)
            }
            Rule::MonthsOn { every, day } => {
                on_day(add(Span::new().try_months(i64::from(*every)))?, *day)
            }
        }
    }

    /// A regra a gravar na próxima ocorrência quando um mês curto encurtou a
    /// data de `from` para `next`: a linha só guarda a data, então sem o dia
    /// original "31/01 → 28/02" seguiria para sempre no dia 28. `None` quando a
    /// regra continua a mesma.
    pub fn pinned(&self, from: Date, next: Date) -> Option<String> {
        let months = match self.rule {
            Rule::Months(n) => n,
            Rule::Years(n) => n.checked_mul(12)?,
            _ => return None,
        };
        // Contada da conclusão, não há dia original a guardar.
        if self.when_done || next.day() >= from.day() {
            return None;
        }
        let day = from.day();
        let suffix = if day == 31 { "st" } else { "th" };
        Some(match months {
            1 => format!("every month on the {day}{suffix}"),
            n => format!("every {n} months on the {day}{suffix}"),
        })
    }
}

/// O dia `day` no mês de `month`, ou o último, se o mês é mais curto.
fn on_day(month: Date, day: u8) -> Option<Date> {
    let day = i8::try_from(day).ok()?.min(month.days_in_month());
    Date::new(month.year(), month.month(), day).ok()
}

fn next_matching(from: Date, accept: impl Fn(Weekday) -> bool) -> Option<Date> {
    let mut day = from;
    for _ in 0..7 {
        day = day.tomorrow().ok()?;
        if accept(day.weekday()) {
            return Some(day);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn next(rule: &str, from: Date) -> Option<Date> {
        Recurrence::parse(rule).expect(rule).next_date(from)
    }

    #[test]
    fn simple_and_counted_forms() {
        let from = date(2026, 12, 9);
        assert_eq!(next("every day", from), Some(date(2026, 12, 10)));
        assert_eq!(next("every week", from), Some(date(2026, 12, 16)));
        assert_eq!(next("every month", from), Some(date(2027, 1, 9)));
        assert_eq!(next("every year", from), Some(date(2027, 12, 9)));
        assert_eq!(next("every 3 days", from), Some(date(2026, 12, 12)));
        assert_eq!(next("every 2 weeks", from), Some(date(2026, 12, 23)));
        assert_eq!(next("every 2 months", from), Some(date(2027, 2, 9)));
        assert_eq!(next("Every 5 Years", from), Some(date(2031, 12, 9)));
    }

    #[test]
    fn month_end_and_leap_day_clamp() {
        assert_eq!(
            next("every month", date(2027, 1, 31)),
            Some(date(2027, 2, 28))
        );
        assert_eq!(
            next("every month", date(2028, 1, 31)),
            Some(date(2028, 2, 29))
        );
        assert_eq!(
            next("every year", date(2028, 2, 29)),
            Some(date(2029, 2, 28))
        );
    }

    #[test]
    fn weekdays_and_named_days() {
        // 2026-12-11 é sexta.
        let friday = date(2026, 12, 11);
        assert_eq!(friday.weekday(), Weekday::Friday);
        assert_eq!(next("every weekday", friday), Some(date(2026, 12, 14)));
        assert_eq!(
            next("every week on Monday", friday),
            Some(date(2026, 12, 14))
        );
        let rule = "every week on Monday, Wednesday";
        assert_eq!(next(rule, date(2026, 12, 14)), Some(date(2026, 12, 16)));
        assert_eq!(next(rule, date(2026, 12, 16)), Some(date(2026, 12, 21)));
    }

    #[test]
    fn day_of_month() {
        let rule = "every month on the 15th";
        assert_eq!(next(rule, date(2026, 12, 1)), Some(date(2026, 12, 15)));
        assert_eq!(next(rule, date(2026, 12, 15)), Some(date(2027, 1, 15)));
        let last = "every month on the 31st";
        assert_eq!(next(last, date(2027, 1, 31)), Some(date(2027, 2, 28)));
        assert_eq!(next(last, date(2027, 2, 28)), Some(date(2027, 3, 31)));
    }

    #[test]
    fn a_clamped_date_keeps_the_original_day_in_the_rule() {
        // A cadeia que a conclusão da tarefa percorre: regra e data novas.
        let walk = |rule: &str, from: Date, steps: usize| {
            let (mut rule, mut date) = (rule.to_owned(), from);
            (0..steps)
                .map(|_| {
                    let parsed = Recurrence::parse(&rule).expect(&rule);
                    let next = parsed.next_date(date).expect("data");
                    if let Some(pinned) = parsed.pinned(date, next) {
                        rule = pinned;
                    }
                    date = next;
                    date
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            walk("every month", date(2027, 1, 31), 4),
            [
                date(2027, 2, 28),
                date(2027, 3, 31),
                date(2027, 4, 30),
                date(2027, 5, 31),
            ]
        );
        assert_eq!(
            walk("every 2 months", date(2026, 12, 31), 4),
            [
                date(2027, 2, 28),
                date(2027, 4, 30),
                date(2027, 6, 30),
                date(2027, 8, 31),
            ]
        );
        assert_eq!(
            walk("every year", date(2028, 2, 29), 4),
            [
                date(2029, 2, 28),
                date(2030, 2, 28),
                date(2031, 2, 28),
                date(2032, 2, 29),
            ]
        );
    }

    #[test]
    fn when_done_suffix() {
        let rule = Recurrence::parse("every 2 days when done").expect("regra válida");
        assert!(rule.when_done);
        assert_eq!(rule.rule, Rule::Days(2));
    }

    #[test]
    fn unsupported_rules() {
        for rule in [
            "",
            "every",
            "daily",
            "every 0 days",
            "every -1 weeks",
            "every other week",
            "every week on",
            "every week on Funday",
            "every month on the 32nd",
            "every month on the last Friday",
            "every 2 weeks on Monday",
            "every day until 2027-01-01",
            "when done",
        ] {
            assert_eq!(Recurrence::parse(rule), None, "{rule}");
        }
    }

    #[test]
    fn huge_counts_do_not_panic() {
        assert_eq!(next("every 4000000000 years", date(2026, 1, 1)), None);
        assert_eq!(next("every 4000000000 days", date(2026, 1, 1)), None);
    }
}
