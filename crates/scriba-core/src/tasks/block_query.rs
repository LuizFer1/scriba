//! Instruções do bloco `tasks`: uma por linha, sem diferenciar maiúsculas.
//! Linha desconhecida ou data inválida vira aviso e o resto continua valendo.

use jiff::{ToSpan, civil::Date};

use super::query::GroupBy;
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

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn parse(body: &str) -> TaskBlock {
        parse_block(body, date(2026, 12, 16))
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
