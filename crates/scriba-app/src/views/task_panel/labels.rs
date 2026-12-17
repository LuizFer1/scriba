//! Rótulos dos grupos do painel de tarefas, compartilhados com o bloco `tasks`.

use gpui_kit::*;
use scriba_core::tasks::{DateBucket, GroupKey};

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
