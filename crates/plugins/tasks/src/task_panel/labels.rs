//! Rótulos dos grupos do painel de tarefas, compartilhados com o bloco `tasks`.

use std::collections::HashMap;
use std::path::Path;

use gpui_kit::*;

use scriba_features::tasks::{DateBucket, GroupKey, Recurrence, Rule, Task, bucket};

use super::PRIORITIES;
use jiff::ToSpan as _;
use jiff::civil::{Date, Weekday};
use scriba_shell::i18n::{Lang, t, t_in, tf_in};

pub(crate) fn group_title(key: &GroupKey) -> SharedString {
    match key {
        GroupKey::Note(path) => path
            .to_string_lossy()
            .trim_end_matches(".md")
            .replace(['/', '\\'], " / ")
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

/// As próximas em partes, na ordem recebida: amanhã (com o dia), até
/// domingo e depois. A data é o prazo, ou o agendamento, ou o início.
pub(super) fn upcoming_parts(
    lang: Lang,
    today: Date,
    tasks: Vec<&Task>,
) -> Vec<(SharedString, Vec<&Task>)> {
    let tomorrow = today.tomorrow().unwrap_or(today);
    let to_sunday = 7 - i64::from(today.weekday().to_monday_one_offset());
    let sunday = today.checked_add(to_sunday.days()).unwrap_or(today);
    let shown = |task: &Task| {
        task.fields
            .due
            .or(task.fields.scheduled)
            .or(task.fields.start)
    };
    let mut parts: [Vec<&Task>; 3] = Default::default();
    for task in tasks {
        let part = match shown(task) {
            Some(date) if date <= tomorrow => 0,
            Some(date) if date <= sunday => 1,
            _ => 2,
        };
        parts[part].push(task);
    }
    // Pela data mostrada na linha (prazo ou agendamento), as sem ela por
    // último; o núcleo ordena só pelo prazo.
    for part in &mut parts {
        part.sort_by_key(|task| {
            let date = task.fields.due.or(task.fields.scheduled);
            (date.is_none(), date)
        });
    }
    let weekday = format!(
        "tasks.weekday.{}",
        tomorrow.weekday().to_monday_one_offset()
    );
    let titles = [
        tf_in(
            lang,
            "tasks.group.tomorrow_dated",
            &[
                ("title", &t_in(lang, "tasks.due.tomorrow_title")),
                ("weekday", &t_in(lang, &weekday)),
                ("day", &tomorrow.day().to_string()),
            ],
        ),
        t_in(lang, "tasks.group.this_week"),
        t_in(lang, "tasks.group.later"),
    ];
    titles
        .into_iter()
        .zip(parts)
        .filter(|(_, part)| !part.is_empty())
        .collect()
}

/// O prazo em linguagem natural: "hoje", "ontem", "amanhã" ou "sáb., 12 dez".
pub(super) fn due_label(lang: Lang, date: Date, today: Date) -> SharedString {
    let near = match today.until(date).map(|span| span.get_days()) {
        Ok(-1) => Some("tasks.due.yesterday"),
        Ok(0) => Some("tasks.due.today"),
        _ => None,
    };
    match near {
        Some(key) => t_in(lang, key),
        None => short_date(lang, date),
    }
}

/// A regra de repetição no idioma dado: "a cada 3 meses"; a que não é
/// reconhecida fica como escrita.
pub fn repeat_label(lang: Lang, text: &str) -> SharedString {
    let Some(recurrence) = Recurrence::parse(text) else {
        return text.to_owned().into();
    };
    let counted = |unit: &str, count: u32| {
        let form = if count == 1 { "one" } else { "other" };
        tf_in(
            lang,
            &format!("tasks.repeat.{unit}.{form}"),
            &[("count", &count.to_string())],
        )
    };
    let weekday = |day: Weekday| {
        t_in(
            lang,
            &format!("calendar.weekday.{}", day.to_monday_one_offset()),
        )
    };
    let on_day = |rule: SharedString, day: u8| {
        tf_in(
            lang,
            "tasks.repeat.on_day",
            &[("rule", &rule), ("day", &day.to_string())],
        )
    };
    let rule = match recurrence.rule {
        Rule::Days(count) => counted("day", count),
        Rule::Weeks(count) => counted("week", count),
        Rule::Months(count) => counted("month", count),
        Rule::Years(count) => counted("year", count),
        Rule::Weekdays => t_in(lang, "tasks.repeat.weekdays"),
        Rule::WeeklyOn(days) => {
            let days: Vec<SharedString> = days.into_iter().map(weekday).collect();
            tf_in(
                lang,
                "tasks.repeat.weekly_on",
                &[("days", &days.join(", "))],
            )
        }
        Rule::MonthlyOn(day) => on_day(counted("month", 1), day),
        Rule::MonthsOn { every, day } => on_day(counted("month", every), day),
    };
    match recurrence.when_done {
        true => tf_in(lang, "tasks.repeat.when_done", &[("rule", &rule)]),
        false => rule,
    }
}

/// Separa da descrição as palavras `#tag` que são tags da tarefa.
pub fn split_tags<'a>(description: &'a str, tags: &[String]) -> (String, Vec<&'a str>) {
    let tagged = |word: &str| {
        word.strip_prefix('#')
            .is_some_and(|tag| tags.iter().any(|known| known == tag))
    };
    let words: Vec<&str> = description.split_whitespace().collect();
    let text = words.iter().filter(|word| !tagged(word)).copied();
    let found = words.iter().filter(|word| tagged(word)).copied().collect();
    (text.collect::<Vec<_>>().join(" "), found)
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

/// Põe cada subtarefa logo abaixo da mãe, com a profundidade dela, quando a mãe
/// está na mesma lista; as demais ficam na ordem recebida.
pub(super) fn nest<'a>(tasks: &[&'a Task]) -> Vec<(&'a Task, usize)> {
    fn push<'a>(
        task: &'a Task,
        depth: usize,
        tasks: &[&'a Task],
        out: &mut Vec<(&'a Task, usize)>,
    ) {
        out.push((task, depth));
        for child in tasks
            .iter()
            .filter(|child| child.path == task.path && child.parent_line == Some(task.line))
        {
            push(child, depth + 1, tasks, out);
        }
    }
    let listed = |line: usize, task: &Task| {
        tasks
            .iter()
            .any(|other| other.path == task.path && other.line == line)
    };
    let mut out = Vec::with_capacity(tasks.len());
    for task in tasks
        .iter()
        .filter(|task| !task.parent_line.is_some_and(|line| listed(line, task)))
    {
        push(task, 0, tasks, &mut out);
    }
    out
}

/// A subtarefa aberta sem data própria segue a mãe que não está feita nem
/// cancelada: fica na parte dela, logo abaixo, e conta no mesmo grupo.
fn follows(child: &Task, mother: &Task, today: Date) -> bool {
    let f = &child.fields;
    let undated = f.due.is_none() && f.scheduled.is_none() && f.start.is_none();
    undated
        && bucket(child, today) == DateBucket::NoDate
        && !matches!(
            bucket(mother, today),
            DateBucket::Done | DateBucket::Cancelled
        )
}

/// O grupo de data de cada tarefa listada, com a subtarefa no da mãe (se ela
/// também está na lista), como `adopt` a mostra.
pub(super) fn buckets<'a>(
    tasks: &[&'a Task],
    today: Date,
) -> HashMap<(&'a Path, usize), DateBucket> {
    let by_line: HashMap<(&Path, usize), &'a Task> = tasks
        .iter()
        .map(|task| ((task.path.as_path(), task.line), *task))
        .collect();
    let mother = |task: &'a Task| -> Option<&'a Task> {
        let found = by_line.get(&(task.path.as_path(), task.parent_line?))?;
        follows(task, found, today).then_some(*found)
    };
    let of = |mut task: &'a Task| {
        while let Some(found) = mother(task) {
            task = found;
        }
        bucket(task, today)
    };
    tasks
        .iter()
        .map(|task| ((task.path.as_path(), task.line), of(task)))
        .collect()
}

/// Leva cada subtarefa que segue a mãe para a parte dela, logo abaixo; repete
/// até as netas chegarem também. Com data própria, fica onde a data a pôs.
pub(super) fn adopt<T>(parts: &mut [(SharedString, Vec<&Task>, T)], today: Date) {
    loop {
        let mut moved = Vec::new();
        for from in 0..parts.len() {
            for (at, child) in parts[from].1.iter().enumerate() {
                let Some(line) = child.parent_line else {
                    continue;
                };
                let home = parts.iter().position(|(_, tasks, _)| {
                    tasks.iter().any(|task| {
                        task.path == child.path && task.line == line && follows(child, task, today)
                    })
                });
                if let Some(to) = home.filter(|&to| to != from) {
                    moved.push((from, at, to));
                }
            }
        }
        if moved.is_empty() {
            return;
        }
        // Tira de trás para frente, para os índices valerem, e põe na ordem.
        let mut taken: Vec<_> = moved
            .iter()
            .rev()
            .map(|&(from, at, to)| (to, parts[from].1.remove(at)))
            .collect();
        taken.reverse();
        for (to, child) in taken {
            parts[to].1.push(child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn today_title_is_written_out_in_each_language() {
        scriba_shell::i18n::add(crate::LOCALES);
        let day = Date::constant(2026, 12, 17);
        assert_eq!(
            today_title(Lang::PtBr, day),
            "Hoje · quinta, 17 de dezembro"
        );
        assert_eq!(today_title(Lang::En, day), "Today · Thursday, December 17");
    }

    #[core::prelude::v1::test]
    fn upcoming_tasks_split_into_tomorrow_this_week_and_later() {
        scriba_shell::i18n::add(crate::LOCALES);
        let today = Date::constant(2026, 12, 15);
        // A agendada sem prazo vem depois na ordem do núcleo e não repete o grupo.
        let note = "- [ ] a [due:: 2026-12-16]\n- [ ] c [due:: 2026-12-18]\n- [ ] d [due:: 2026-12-25]\n- [ ] b [scheduled:: 2026-12-16]\n";
        let tasks = scriba_features::tasks::parse_note(std::path::Path::new("n.md"), note);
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
    fn subtasks_follow_their_parent_one_level_in() {
        let note = "- [ ] a\n  - [ ] a1\n- [ ] b\n";
        let tasks = scriba_features::tasks::parse_note(std::path::Path::new("n.md"), note);
        // A ordem do núcleo pode separar a filha da mãe.
        let sorted = vec![&tasks[0], &tasks[2], &tasks[1]];
        let shape: Vec<(&str, usize)> = nest(&sorted)
            .into_iter()
            .map(|(task, depth)| (task.description.as_str(), depth))
            .collect();
        assert_eq!(shape, [("a", 0), ("a1", 1), ("b", 0)]);
        // Sem a mãe na lista, a filha fica no nível de cima.
        assert_eq!(nest(&[&tasks[1]])[0].1, 0);
    }

    #[core::prelude::v1::test]
    fn repeat_rules_are_written_in_each_language() {
        scriba_shell::i18n::add(crate::LOCALES);
        assert_eq!(repeat_label(Lang::PtBr, "every 3 months"), "a cada 3 meses");
        assert_eq!(repeat_label(Lang::PtBr, "every day"), "todo dia");
        assert_eq!(
            repeat_label(Lang::En, "every week on Monday when done"),
            "every week on Mon, when done"
        );
        assert_eq!(repeat_label(Lang::PtBr, "whenever"), "whenever");
    }

    #[core::prelude::v1::test]
    fn undated_subtasks_join_their_parents_part() {
        let note = "- [ ] a [due:: 2026-12-16]\n  - [ ] a1\n  - [ ] a2\n- [ ] b\n";
        let tasks = scriba_features::tasks::parse_note(std::path::Path::new("n.md"), note);
        let mut parts = vec![
            (SharedString::from("dated"), vec![&tasks[0]], ()),
            (
                SharedString::from("none"),
                vec![&tasks[1], &tasks[2], &tasks[3]],
                (),
            ),
        ];
        adopt(&mut parts, Date::constant(2026, 12, 15));
        let names = |list: &[&Task]| {
            list.iter()
                .map(|t| t.description.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&parts[0].1), ["a", "a1", "a2"]);
        assert_eq!(names(&parts[1].1), ["b"]);
    }

    #[core::prelude::v1::test]
    fn undated_subtasks_count_in_their_parents_bucket() {
        let note = "- [ ] a [due:: 2026-12-16]\n  - [ ] a1\n    - [ ] a11\n  \
                    - [ ] a2 [start:: 2026-01-01]\n- [x] b\n  - [ ] b1\n- [ ] c\n";
        let tasks = scriba_features::tasks::parse_note(std::path::Path::new("n.md"), note);
        let listed: Vec<&Task> = tasks.iter().collect();
        let found = buckets(&listed, Date::constant(2026, 12, 15));
        let of = |index: usize| found[&(tasks[index].path.as_path(), tasks[index].line)];
        // a1 e a11 seguem a mãe; a2 tem data própria; b1 não segue a mãe feita.
        let expected = [
            DateBucket::Upcoming,
            DateBucket::Upcoming,
            DateBucket::Upcoming,
            DateBucket::NoDate,
            DateBucket::Done,
            DateBucket::NoDate,
            DateBucket::NoDate,
        ];
        assert_eq!((0..tasks.len()).map(of).collect::<Vec<_>>(), expected);
        // Sem a mãe na lista (uma busca), a subtarefa fica no próprio grupo.
        let found = buckets(&listed[1..2], Date::constant(2026, 12, 15));
        assert_eq!(found.values().collect::<Vec<_>>(), [&DateBucket::NoDate]);
    }

    #[core::prelude::v1::test]
    fn due_dates_are_written_in_natural_language() {
        scriba_shell::i18n::add(crate::LOCALES);
        let today = Date::constant(2026, 12, 15);
        let due = |date| due_label(Lang::PtBr, date, today).to_string();
        assert_eq!(due(Date::constant(2026, 12, 14)), "ontem");
        assert_eq!(due(today), "hoje");
        assert_eq!(due(Date::constant(2026, 12, 16)), "qua., 16 dez");
        assert_eq!(due(Date::constant(2026, 12, 12)), "sáb., 12 dez");
        assert_eq!(
            due_label(Lang::En, Date::constant(2026, 12, 17), today),
            "Thu, Dec 17"
        );
    }
}
