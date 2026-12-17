//! Rótulos dos grupos do painel de tarefas, compartilhados com o bloco `tasks`.

use gpui_kit::*;
use scriba_core::tasks::{DateBucket, GroupKey};

use super::PRIORITIES;
use crate::i18n::{t, tf};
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

/// Título do grupo de hoje, com o dia por extenso no idioma da interface.
pub(super) fn today_title(today: Date) -> SharedString {
    tf(
        "tasks.group.today_dated",
        &[
            ("title", &t("tasks.filter.today")),
            (
                "weekday",
                &t(&format!(
                    "tasks.weekday.{}",
                    today.weekday().to_monday_one_offset()
                )),
            ),
            ("month", &t(&format!("calendar.month.{}", today.month()))),
            ("day", &today.day().to_string()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, set_language};

    #[core::prelude::v1::test]
    fn today_title_is_written_out_in_each_language() {
        let day = Date::constant(2026, 12, 17);
        set_language(Lang::PtBr);
        assert_eq!(today_title(day), "Hoje · quinta, 17 de dezembro");
        set_language(Lang::En);
        assert_eq!(today_title(day), "Today · Thursday, December 17");
        set_language(Lang::PtBr);
    }
}
