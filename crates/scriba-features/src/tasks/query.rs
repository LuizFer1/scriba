//! Filtros, agrupamento e ordenação do painel de tarefas (D36).

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::PathBuf;

use jiff::civil::Date;

use super::model::{Priority, Status, Task};

/// Em que parte do painel a tarefa cai. Cada tarefa tem exatamente uma, e a
/// ordem das variantes é a ordem dos grupos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DateBucket {
    /// Aberta com prazo antes de hoje.
    Overdue,
    /// Aberta, com prazo hoje ou agendada para hoje ou antes.
    Today,
    /// Aberta, com prazo, agendamento ou início no futuro.
    Upcoming,
    /// Aberta sem prazo nem agendamento (e sem início futuro).
    NoDate,
    Done,
    Cancelled,
}

pub fn bucket(task: &Task, today: Date) -> DateBucket {
    match task.status {
        Status::Done => return DateBucket::Done,
        Status::Cancelled => return DateBucket::Cancelled,
        _ => {}
    }
    let f = &task.fields;
    if f.due.is_some_and(|d| d < today) {
        DateBucket::Overdue
    } else if f.due == Some(today) || f.scheduled.is_some_and(|d| d <= today) {
        DateBucket::Today
    } else if f.due.is_some() || f.scheduled.is_some() || f.start.is_some_and(|d| d > today) {
        DateBucket::Upcoming
    } else {
        DateBucket::NoDate
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    /// Tudo, inclusive concluídas e canceladas.
    #[default]
    All,
    /// Só as abertas: sem concluídas nem canceladas.
    Open,
    Today,
    Upcoming,
    Overdue,
    NoDate,
    Done,
}

impl Filter {
    pub fn accepts(self, bucket: DateBucket) -> bool {
        match self {
            Self::All => true,
            Self::Open => !matches!(bucket, DateBucket::Done | DateBucket::Cancelled),
            Self::Today => bucket == DateBucket::Today,
            Self::Upcoming => bucket == DateBucket::Upcoming,
            Self::Overdue => bucket == DateBucket::Overdue,
            Self::NoDate => bucket == DateBucket::NoDate,
            Self::Done => bucket == DateBucket::Done,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub filter: Filter,
    /// Trecho da descrição, sem diferenciar maiúsculas. Vazio não filtra.
    pub text: String,
    /// Com ou sem `#`; `a` também encontra `a/b`. Vazio não filtra.
    pub tag: String,
}

/// Tarefas que passam na consulta, já ordenadas.
pub fn select<'a>(
    tasks: impl IntoIterator<Item = &'a Task>,
    query: &Query,
    today: Date,
) -> Vec<&'a Task> {
    let text = query.text.trim().to_lowercase();
    let tag = query.tag.trim().trim_start_matches('#').to_lowercase();
    let nested = format!("{tag}/");
    let mut found: Vec<&Task> = tasks
        .into_iter()
        .filter(|t| query.filter.accepts(bucket(t, today)))
        .filter(|t| text.is_empty() || t.description.to_lowercase().contains(&text))
        .filter(|t| {
            tag.is_empty()
                || t.tags.iter().any(|own| {
                    let own = own.to_lowercase();
                    own == tag || own.starts_with(&nested)
                })
        })
        .collect();
    sort_tasks(&mut found);
    found
}

/// Sem prioridade fica entre média e baixa, como no Obsidian Tasks.
fn rank(priority: Option<Priority>) -> u8 {
    match priority {
        Some(Priority::Highest) => 5,
        Some(Priority::High) => 4,
        Some(Priority::Medium) => 3,
        None => 2,
        Some(Priority::Low) => 1,
        Some(Priority::Lowest) => 0,
    }
}

/// Prazo (sem prazo por último), prioridade, nota e linha.
pub fn sort_tasks(tasks: &mut [&Task]) {
    tasks.sort_by(|a, b| {
        let key = |t: &Task| {
            (
                t.fields.due.is_none(),
                t.fields.due,
                Reverse(rank(t.fields.priority)),
            )
        };
        key(a)
            .cmp(&key(b))
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.line.cmp(&b.line))
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupBy {
    Note,
    Date,
    Priority,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum GroupKey {
    Note(PathBuf),
    Date(DateBucket),
    Priority(Option<Priority>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group<'a> {
    pub key: GroupKey,
    pub tasks: Vec<&'a Task>,
}

/// Divide em grupos, mantendo a ordem recebida dentro de cada um. Notas saem em
/// ordem de caminho, datas na ordem de [`DateBucket`] e prioridades da maior
/// para a menor.
pub fn group<'a>(tasks: &[&'a Task], by: GroupBy, today: Date) -> Vec<Group<'a>> {
    let mut groups: Vec<Group<'a>> = Vec::new();
    let mut index: HashMap<GroupKey, usize> = HashMap::new();
    for &task in tasks {
        let key = match by {
            GroupBy::Note => GroupKey::Note(task.path.clone()),
            GroupBy::Date => GroupKey::Date(bucket(task, today)),
            GroupBy::Priority => GroupKey::Priority(task.fields.priority),
        };
        let at = *index.entry(key.clone()).or_insert_with(|| {
            groups.push(Group {
                key,
                tasks: Vec::new(),
            });
            groups.len() - 1
        });
        groups[at].tasks.push(task);
    }
    groups.sort_by(|a, b| match (&a.key, &b.key) {
        (GroupKey::Note(a), GroupKey::Note(b)) => a.cmp(b),
        (GroupKey::Date(a), GroupKey::Date(b)) => a.cmp(b),
        (GroupKey::Priority(a), GroupKey::Priority(b)) => rank(*b).cmp(&rank(*a)),
        _ => std::cmp::Ordering::Equal,
    });
    groups
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use jiff::civil::date;

    use super::*;
    use crate::tasks::parse_note;

    const TODAY: Date = date(2026, 12, 9);

    fn vault() -> Vec<Task> {
        let mut tasks = parse_note(
            Path::new("b.md"),
            "- [ ] atrasada [due:: 2026-12-08]\n\
             - [ ] hoje [due:: 2026-12-09] [priority:: low] #Casa/sala\n\
             - [ ] agendada ontem [scheduled:: 2026-12-08]\n\
             - [ ] futura [due:: 2026-12-20]\n\
             - [ ] começa depois [start:: 2027-01-01]\n\
             - [ ] solta AÇÃO\n\
             - [ ] já começada [start:: 2026-01-01]\n\
             - [x] feita [due:: 2026-12-01]\n\
             - [-] cancelada\n",
        );
        tasks.extend(parse_note(
            Path::new("a.md"),
            "- [ ] hoje alta [due:: 2026-12-09] [priority:: high]\n\
             - [ ] hoje sem [due:: 2026-12-09]\n",
        ));
        tasks
    }

    fn names<'a>(tasks: &[&'a Task]) -> Vec<&'a str> {
        tasks.iter().map(|t| t.description.as_str()).collect()
    }

    fn run(filter: Filter, text: &str, tag: &str) -> Vec<String> {
        let tasks = vault();
        let query = Query {
            filter,
            text: text.into(),
            tag: tag.into(),
        };
        names(&select(&tasks, &query, TODAY))
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn fixed_filters() {
        assert_eq!(run(Filter::Overdue, "", ""), ["atrasada"]);
        assert_eq!(
            run(Filter::Today, "", ""),
            ["hoje alta", "hoje sem", "hoje #Casa/sala", "agendada ontem"]
        );
        assert_eq!(run(Filter::Upcoming, "", ""), ["futura", "começa depois"]);
        assert_eq!(run(Filter::NoDate, "", ""), ["solta AÇÃO", "já começada"]);
        assert_eq!(run(Filter::Done, "", ""), ["feita"]);
        assert_eq!(run(Filter::All, "", "").len(), 11);
        assert_eq!(run(Filter::Open, "", "").len(), 9);
    }

    #[test]
    fn text_and_tag() {
        assert_eq!(run(Filter::All, "ação", ""), ["solta AÇÃO"]);
        assert_eq!(run(Filter::All, "", "#casa"), ["hoje #Casa/sala"]);
        assert!(run(Filter::All, "", "cas").is_empty());
        assert!(run(Filter::Overdue, "hoje", "").is_empty());
    }

    #[test]
    fn grouping() {
        let tasks = vault();
        let all = select(&tasks, &Query::default(), TODAY);

        let by_note = group(&all, GroupBy::Note, TODAY);
        assert_eq!(by_note.len(), 2);
        assert_eq!(by_note[0].key, GroupKey::Note("a.md".into()));
        assert_eq!(names(&by_note[0].tasks), ["hoje alta", "hoje sem"]);

        let by_date: Vec<GroupKey> = group(&all, GroupBy::Date, TODAY)
            .into_iter()
            .map(|g| g.key)
            .collect();
        use DateBucket::*;
        assert_eq!(
            by_date,
            [Overdue, Today, Upcoming, NoDate, Done, Cancelled].map(GroupKey::Date)
        );

        let by_priority: Vec<GroupKey> = group(&all, GroupBy::Priority, TODAY)
            .into_iter()
            .map(|g| g.key)
            .collect();
        assert_eq!(
            by_priority,
            [Some(Priority::High), None, Some(Priority::Low)].map(GroupKey::Priority)
        );
    }

    #[test]
    fn empty_vault() {
        let none: Vec<Task> = Vec::new();
        assert!(select(&none, &Query::default(), TODAY).is_empty());
        assert!(group(&[], GroupBy::Date, TODAY).is_empty());
    }
}
