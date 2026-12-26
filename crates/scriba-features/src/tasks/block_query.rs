//! Instruções do bloco `tasks`: uma por linha, sem diferenciar maiúsculas.
//! Linha desconhecida ou data inválida vira aviso e o resto continua valendo.

use jiff::{ToSpan, civil::Date};

use super::model::{Status, Task};
use super::query::{GroupBy, sort_tasks};
use super::syntax::parse_date;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DueCmp {
    Before,
    After,
    On,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    Done,
    NotDone,
    Due(DueCmp, Date),
    /// Texto já em minúsculas.
    PathIncludes(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockWarning {
    /// Número da linha, a partir de 1.
    pub line: usize,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskBlock {
    pub conditions: Vec<Condition>,
    pub group: Option<GroupBy>,
    pub warnings: Vec<BlockWarning>,
}

pub fn parse_block(body: &str, today: Date) -> TaskBlock {
    let mut block = TaskBlock::default();
    for (index, raw) in body.lines().enumerate() {
        let line = raw.trim().to_lowercase();
        if line.is_empty() {
            continue;
        }
        match parse_line(&line, today) {
            Some(Instruction::Condition(condition)) => block.conditions.push(condition),
            Some(Instruction::Group(by)) => block.group = Some(by),
            None => block.warnings.push(BlockWarning {
                line: index + 1,
                text: raw.trim().to_string(),
            }),
        }
    }
    block
}

enum Instruction {
    Condition(Condition),
    Group(GroupBy),
}

fn parse_line(line: &str, today: Date) -> Option<Instruction> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let condition = match words.as_slice() {
        ["done"] => Condition::Done,
        ["not", "done"] => Condition::NotDone,
        ["due", cmp, date] => Condition::Due(due_cmp(cmp)?, block_date(date, today)?),
        ["path", "includes", ..] => {
            let text = line.split_once("includes")?.1.trim();
            Condition::PathIncludes(text.to_string())
        }
        ["group", "by", by] => return group_by(by).map(Instruction::Group),
        _ => return None,
    };
    Some(Instruction::Condition(condition))
}

fn due_cmp(word: &str) -> Option<DueCmp> {
    match word {
        "before" => Some(DueCmp::Before),
        "after" => Some(DueCmp::After),
        "on" => Some(DueCmp::On),
        _ => None,
    }
}

fn block_date(word: &str, today: Date) -> Option<Date> {
    match word {
        "today" => Some(today),
        "tomorrow" => today.checked_add(1.day()).ok(),
        _ => parse_date(word),
    }
}

fn group_by(word: &str) -> Option<GroupBy> {
    match word {
        "note" | "filename" => Some(GroupBy::Note),
        "date" | "due" => Some(GroupBy::Date),
        "priority" => Some(GroupBy::Priority),
        _ => None,
    }
}

/// Tarefas que cumprem todas as condições do bloco, já ordenadas. O
/// agrupamento (`block.group`) fica com [`super::group`].
pub fn select_block<'a>(
    tasks: impl IntoIterator<Item = &'a Task>,
    block: &TaskBlock,
) -> Vec<&'a Task> {
    let mut found: Vec<&Task> = tasks
        .into_iter()
        .filter(|task| block.conditions.iter().all(|c| c.accepts(task)))
        .collect();
    sort_tasks(&mut found);
    found
}

impl Condition {
    fn accepts(&self, task: &Task) -> bool {
        match self {
            Self::Done => task.status == Status::Done,
            Self::NotDone => task.status.is_open(),
            Self::Due(cmp, date) => task.fields.due.is_some_and(|due| match cmp {
                DueCmp::Before => due < *date,
                DueCmp::After => due > *date,
                DueCmp::On => due == *date,
            }),
            Self::PathIncludes(text) => task
                .path
                .to_string_lossy()
                .to_lowercase()
                .replace('\\', "/")
                .contains(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use jiff::civil::date;

    use super::*;
    use crate::tasks::{GroupBy as G, GroupKey, group, parse_note};

    fn parse(body: &str) -> TaskBlock {
        parse_block(body, date(2026, 12, 16))
    }

    fn vault() -> Vec<Task> {
        let mut tasks = parse_note(
            Path::new("Projetos/B.md"),
            "- [ ] b1 [due:: 2026-12-20]\n- [ ] b2 [due:: 2026-12-10]\n- [x] b3 [due:: 2026-12-01]\n",
        );
        tasks.extend(parse_note(
            Path::new("a.md"),
            "- [ ] a1 [due:: 2026-12-12]\n- [-] a2 [due:: 2026-12-02]\n- [ ] a3\n",
        ));
        tasks
    }

    fn names<'a>(tasks: &[&'a Task]) -> Vec<&'a str> {
        tasks.iter().map(|t| t.description.as_str()).collect()
    }

    #[test]
    fn document_example_groups_by_note() {
        let tasks = vault();
        let block = parse("not done\ndue before 2026-12-15\ngroup by note");
        let found = select_block(&tasks, &block);
        assert_eq!(names(&found), ["b2", "a1"]);
        let groups = group(&found, G::Note, date(2026, 12, 16));
        let keys: Vec<_> = groups.iter().map(|g| g.key.clone()).collect();
        assert_eq!(
            keys,
            [
                GroupKey::Note("Projetos/B.md".into()),
                GroupKey::Note("a.md".into())
            ]
        );
        assert_eq!(names(&groups[0].tasks), ["b2"]);
    }

    #[test]
    fn done_excludes_cancelled() {
        let tasks = vault();
        assert_eq!(names(&select_block(&tasks, &parse("done"))), ["b3"]);
    }

    #[test]
    fn path_includes_ignores_case() {
        let tasks = vault();
        let found = select_block(&tasks, &parse("path includes projetos/b"));
        assert_eq!(names(&found), ["b3", "b2", "b1"]);
    }

    #[test]
    fn empty_block_lists_everything() {
        let tasks = vault();
        assert_eq!(select_block(&tasks, &parse("")).len(), 6);
    }

    #[test]
    fn due_on_requires_a_due_date() {
        let tasks = vault();
        assert_eq!(
            names(&select_block(&tasks, &parse("due on 2026-12-12"))),
            ["a1"]
        );
    }

    #[test]
    fn done_and_not_done() {
        let block = parse("done\nNOT   Done");
        assert_eq!(block.conditions, [Condition::Done, Condition::NotDone]);
        assert!(block.warnings.is_empty());
    }

    #[test]
    fn due_with_literal_today_and_tomorrow() {
        let block = parse("due before 2027-01-01\ndue after today\nDue On Tomorrow");
        assert_eq!(
            block.conditions,
            [
                Condition::Due(DueCmp::Before, date(2027, 1, 1)),
                Condition::Due(DueCmp::After, date(2026, 12, 16)),
                Condition::Due(DueCmp::On, date(2026, 12, 17)),
            ]
        );
    }

    #[test]
    fn path_includes_keeps_spaces_lowercased() {
        let block = parse("path includes Projetos/Meu Plano");
        assert_eq!(
            block.conditions,
            [Condition::PathIncludes("projetos/meu plano".into())]
        );
    }

    #[test]
    fn group_by_with_synonyms() {
        for (text, by) in [
            ("note", GroupBy::Note),
            ("filename", GroupBy::Note),
            ("date", GroupBy::Date),
            ("due", GroupBy::Date),
            ("Priority", GroupBy::Priority),
        ] {
            assert_eq!(parse(&format!("group by {text}")).group, Some(by));
        }
    }

    #[test]
    fn blank_lines_are_ignored_and_unknown_warns_with_line() {
        let block = parse("done\n\n  \nsort by due\nnot done");
        assert_eq!(block.conditions.len(), 2);
        assert_eq!(
            block.warnings,
            [BlockWarning {
                line: 4,
                text: "sort by due".into()
            }]
        );
    }

    #[test]
    fn invalid_date_warns_and_rest_still_applies() {
        let block = parse("due before 2026-13-40\ngroup by what\ndone");
        assert_eq!(block.conditions, [Condition::Done]);
        let lines: Vec<usize> = block.warnings.iter().map(|w| w.line).collect();
        assert_eq!(lines, [1, 2]);
        assert_eq!(block.group, None);
    }
}
