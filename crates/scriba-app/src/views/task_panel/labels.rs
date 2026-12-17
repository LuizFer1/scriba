//! Rótulos dos grupos do painel de tarefas, compartilhados com o bloco `tasks`.

use gpui_kit::*;
use scriba_core::tasks::{DateBucket, GroupKey, Task};

use super::PRIORITIES;
use crate::i18n::{Lang, t, t_in, tf_in};
use jiff::civil::Date;

pub(crate) fn group_title(key: &GroupKey) -> SharedString {
    match key {
        GroupKey::Note(path) => path
            .to_string_lossy()
            .trim_end_matches(".md")
            .to_owned()
            .into(),
        GroupKey::Date(bucket) => t(match bucket {
            DateBucket::Overdue => "tasks.filter.overdue",
            DateBucket::Today => "tasks.filter.today",
            DateBucket::Upcoming => "tasks.filter.upcoming",
            DateBucket::NoDate => "tasks.filter.no_date",
            DateBucket::Done => "tasks.filter.done",
            DateBucket::Cancelled => "tasks.cancelled",
        }),
        GroupKey::Priority(priority) => t(PRIORITIES
            .iter()
            .find(|(known, _)| known == priority)
            .map_or("tasks.priority.none", |(_, key)| key)),
    }
}

/// Título do grupo de hoje, com o dia por extenso no idioma dado.
pub(super) fn today_title(lang: Lang, today: Date) -> SharedString {
    tf_in(
        lang,
        "tasks.group.today_dated",
        &[
            ("title", &t_in(lang, "tasks.filter.today")),
            (
                "weekday",
                &t_in(
                    lang,
                    &format!("tasks.weekday.{}", today.weekday().to_monday_one_offset()),
                ),
            ),
            (
                "month",
                &t_in(lang, &format!("calendar.month.{}", today.month())),
            ),
            ("day", &today.day().to_string()),
        ],
    )
}

/// As próximas em partes: amanhã (com o dia), até domingo e depois. Uma
/// tarefa sem data própria (subtarefa) fica na parte da anterior.
pub(super) fn upcoming_parts(
    lang: Lang,
    today: Date,
    tasks: Vec<&Task>,
) -> Vec<(SharedString, Vec<&Task>)> {
    let tomorrow = today.tomorrow().unwrap_or(today);
    let sunday = today
        .checked_add(jiff::Span::new().days(7 - today.weekday().to_monday_one_offset() as i64))
        .unwrap_or(today);
    let mut parts: Vec<(u8, Vec<&Task>)> = Vec::new();
    for task in tasks {
        let fields = &task.fields;
        let date = [fields.due, fields.scheduled, fields.start]
            .into_iter()
            .flatten()
            .min();
        let part = match date {
            Some(date) if date <= tomorrow => 0,
            Some(date) if date <= sunday => 1,
            Some(_) => 2,
            None => parts.last().map_or(2, |(part, _)| *part),
        };
        match parts.last_mut() {
            Some((last, list)) if *last == part => list.push(task),
            _ => parts.push((part, vec![task])),
        }
    }
    parts
        .into_iter()
        .map(|(part, list)| {
            let title = match part {
                0 => tf_in(
                    lang,
                    "tasks.group.tomorrow_dated",
                    &[
                        ("title", &t_in(lang, "tasks.due.tomorrow_title")),
                        (
                            "weekday",
                            &t_in(
                                lang,
                                &format!(
                                    "tasks.weekday.{}",
                                    tomorrow.weekday().to_monday_one_offset()
                                ),
                            ),
                        ),
                        ("day", &tomorrow.day().to_string()),
                    ],
                ),
                1 => t_in(lang, "tasks.group.this_week"),
                _ => t_in(lang, "tasks.group.later"),
            };
            (title, list)
        })
        .collect()
}

/// O prazo em linguagem natural: "hoje", "ontem", "amanhã" ou "sáb., 12 dez".
pub(super) fn due_label(lang: Lang, date: Date, today: Date) -> SharedString {
    let near = match today.until(date).map(|span| span.get_days()) {
        Ok(-1) => Some("tasks.due.yesterday"),
        Ok(0) => Some("tasks.due.today"),
        Ok(1) => Some("tasks.due.tomorrow"),
        _ => None,
    };
    match near {
        Some(key) => t_in(lang, key),
        None => short_date(lang, date),
    }
}

/// A data curta: "sáb., 12 dez", "Sat, Dec 12".
pub(super) fn short_date(lang: Lang, date: Date) -> SharedString {
    let month = t_in(lang, &format!("calendar.month.{}", date.month()));
    tf_in(
        lang,
        "tasks.due.date",
        &[
            (
                "weekday",
                &t_in(
                    lang,
                    &format!("calendar.weekday.{}", date.weekday().to_monday_one_offset()),
                ),
            ),
            ("day", &date.day().to_string()),
            ("month", &month.chars().take(3).collect::<String>()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn today_title_is_written_out_in_each_language() {
        let day = Date::constant(2026, 12, 17);
        assert_eq!(
            today_title(Lang::PtBr, day),
            "Hoje · quinta, 17 de dezembro"
        );
        assert_eq!(today_title(Lang::En, day), "Today · Thursday, December 17");
    }

    #[core::prelude::v1::test]
    fn upcoming_tasks_split_into_tomorrow_this_week_and_later() {
        let today = Date::constant(2026, 12, 15);
        let note = "- [ ] a [due:: 2026-12-16]\n  - [ ] b\n- [ ] c [due:: 2026-12-18]\n- [ ] d [due:: 2026-12-25]\n";
        let tasks = scriba_core::tasks::parse_note(std::path::Path::new("n.md"), note);
        let parts = upcoming_parts(Lang::PtBr, today, tasks.iter().collect());
        let shape: Vec<(String, usize)> = parts
            .iter()
            .map(|(title, list)| (title.to_string(), list.len()))
            .collect();
        assert_eq!(
            shape,
            [
                ("Amanhã · quarta, 16".to_owned(), 2),
                ("Até domingo".to_owned(), 1),
                ("Mais adiante".to_owned(), 1)
            ]
        );
    }

    #[core::prelude::v1::test]
    fn due_dates_are_written_in_natural_language() {
        let today = Date::constant(2026, 12, 15);
        let due = |date| due_label(Lang::PtBr, date, today).to_string();
        assert_eq!(due(Date::constant(2026, 12, 14)), "ontem");
        assert_eq!(due(today), "hoje");
        assert_eq!(due(Date::constant(2026, 12, 12)), "sáb., 12 dez");
        assert_eq!(
            due_label(Lang::En, Date::constant(2026, 12, 17), today),
            "Thu, Dec 17"
        );
    }
}
