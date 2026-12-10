//! Leitura das tarefas de uma nota.

use std::ops::Range;
use std::path::Path;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};

use super::model::{Status, Task};
use super::syntax;

/// Trechos da nota onde não há tarefas, e os títulos.
#[derive(Default)]
struct Outline {
    skipped: Vec<Range<usize>>,
    headings: Vec<(usize, String)>,
}

/// Tamanho do frontmatter, que só existe no começo do arquivo.
fn frontmatter_len(source: &str) -> usize {
    let mut lines = source.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return 0;
    };
    if first.trim_start_matches('\u{feff}').trim_end() != "---" {
        return 0;
    }
    let mut len = first.len();
    for line in lines {
        len += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return len;
        }
    }
    0
}

fn outline(source: &str) -> Outline {
    let mut offset = frontmatter_len(source);
    if offset == 0 && source.starts_with('\u{feff}') {
        offset = '\u{feff}'.len_utf8();
    }
    let mut found = Outline::default();
    if offset > 0 {
        found.skipped.push(0..offset);
    }

    let mut quotes = 0usize;
    let mut heading: Option<(usize, String)> = None;
    for (event, range) in Parser::new(&source[offset..]).into_offset_iter() {
        let range = range.start + offset..range.end + offset;
        match event {
            Event::Start(Tag::CodeBlock(_)) => found.skipped.push(range),
            Event::Start(Tag::HtmlBlock)
                if source[range.clone()].trim_start().starts_with("<!--") =>
            {
                found.skipped.push(range);
            }
            Event::Start(Tag::BlockQuote(_)) => quotes += 1,
            Event::End(TagEnd::BlockQuote(_)) => quotes = quotes.saturating_sub(1),
            // Título dentro de citação não abre seção na nota.
            Event::Start(Tag::Heading { .. }) if quotes == 0 => {
                heading = Some((range.start, String::new()));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((start, text)) = heading.take() {
                    found.headings.push((start, text.trim().to_owned()));
                }
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some((_, title)) = &mut heading {
                    title.push_str(&text);
                }
            }
            _ => {}
        }
    }
    found
}

/// Todas as tarefas da nota, na ordem do arquivo.
pub fn parse_note(path: &Path, source: &str) -> Vec<Task> {
    let outline = outline(source);
    let mut headings = outline.headings.iter().peekable();
    let mut heading: Option<&str> = None;
    let mut tasks = Vec::new();
    // Itens de tarefa abertos: `(citação, recuo, linha)`.
    let mut parents: Vec<(usize, usize, usize)> = Vec::new();
    let mut after_blank = true;
    let mut offset = 0;

    for (number, full) in source.split_inclusive('\n').enumerate() {
        let number = number + 1;
        let line_at = offset;
        offset += full.len();

        let (mut text, _) = syntax::split_eol(full);
        let mut start = line_at;
        if line_at == 0
            && let Some(rest) = text.strip_prefix('\u{feff}')
        {
            start += text.len() - rest.len();
            text = rest;
        }

        while let Some((at, title)) = headings.peek() {
            if *at >= offset {
                break;
            }
            heading = Some(title);
            parents.clear();
            headings.next();
        }

        let (quote_depth, indent, content_at) = syntax::line_prefix(text);
        let content = &text[content_at..];
        if content.is_empty() {
            after_blank = true;
            continue;
        }
        // Linha de continuação preguiçosa não fecha o item de lista.
        let lazy = !after_blank
            && syntax::bullet_len(content).is_none()
            && !["#", "```", "~~~", "---", "***", "___"]
                .iter()
                .any(|mark| content.starts_with(mark));
        after_blank = false;
        if parents.last().is_some_and(|p| p.0 != quote_depth) {
            parents.clear();
        }
        if !lazy {
            while parents.last().is_some_and(|p| p.1 >= indent) {
                parents.pop();
            }
        }

        let Some(parts) = syntax::split_line(text) else {
            continue;
        };
        let marker = start + parts.bullet_at;
        if outline.skipped.iter().any(|r| r.contains(&marker)) {
            continue;
        }

        let scan = syntax::scan(parts.body);
        let description = syntax::description_of(parts.body, &scan);
        tasks.push(Task {
            path: path.to_path_buf(),
            line: number,
            range: start..start + text.len(),
            raw: text.to_owned(),
            indent: parts.indent,
            quote_depth: parts.quote_depth,
            status: Status::from_char(parts.status),
            tags: syntax::tags_of(&description),
            description,
            fields: syntax::fields_of(&scan),
            format: syntax::format_of(&scan),
            block_id: scan
                .block_id
                .as_ref()
                .map(|r| parts.body[r.start + 1..r.end].to_owned()),
            parent_line: parents.last().map(|p| p.2),
            heading: heading.map(str::to_owned),
        });
        parents.push((quote_depth, indent, number));
    }
    tasks
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::tasks::{FieldKey, Format, OnCompletion, Priority};

    fn parse(source: &str) -> Vec<Task> {
        parse_note(Path::new("nota.md"), source)
    }

    fn one(line: &str) -> Task {
        let mut tasks = parse(line);
        assert_eq!(tasks.len(), 1, "{line:?}");
        tasks.remove(0)
    }

    #[test]
    fn empty_input_and_non_tasks() {
        assert!(parse("").is_empty());
        let source = "- item\n- [[Nota]]\n- [a](http://x)\n[ ] solto\n-[ ] colado\n-- [ ] x\n\
                      - [] vazio\n- [ ]colado\n";
        assert!(parse(source).is_empty(), "{:?}", parse(source));
    }

    #[test]
    fn bullets_indent_quotes_and_statuses() {
        let source = "- [ ] a\n* [x] b\n+ [X] c\n1. [-] d\n2) [/] e\n> - [?] f\n- [ ]\n";
        let tasks = parse(source);
        let statuses: Vec<Status> = tasks.iter().map(|t| t.status).collect();
        assert_eq!(
            statuses,
            [
                Status::Todo,
                Status::Done,
                Status::Done,
                Status::Cancelled,
                Status::InProgress,
                Status::Custom('?'),
                Status::Todo,
            ]
        );
        assert_eq!(tasks[5].quote_depth, 1);
        assert_eq!(tasks[6].description, "");
    }

    #[test]
    fn every_dataview_field() {
        let task = one(
            "- [ ] Fazer [due:: 2026-12-15] [scheduled:: 2026-12-14] [start:: 2026-12-13] \
             [created:: 2026-12-01] [completion:: 2026-12-16] [cancelled:: 2026-12-17] \
             [repeat:: every week] [priority:: highest] [id:: abc] [dependsOn:: a, b] \
             [onCompletion:: delete]",
        );
        let f = &task.fields;
        assert_eq!(task.format, Format::Dataview);
        assert_eq!(task.description, "Fazer");
        assert_eq!(f.due, Some(date(2026, 12, 15)));
        assert_eq!(f.scheduled, Some(date(2026, 12, 14)));
        assert_eq!(f.start, Some(date(2026, 12, 13)));
        assert_eq!(f.created, Some(date(2026, 12, 1)));
        assert_eq!(f.completion, Some(date(2026, 12, 16)));
        assert_eq!(f.cancelled, Some(date(2026, 12, 17)));
        assert_eq!(f.repeat.as_deref(), Some("every week"));
        assert_eq!(f.priority, Some(Priority::Highest));
        assert_eq!(f.id.as_deref(), Some("abc"));
        assert_eq!(f.depends_on, ["a", "b"]);
        assert_eq!(f.on_completion, Some(OnCompletion::Delete));
        assert!(f.invalid.is_empty());
    }

    #[test]
    fn every_emoji_field() {
        let task = one(
            "- [ ] Fazer \u{23EB} \u{1F501} every month on the 15th \u{2795} 2026-12-01 \
             \u{1F6EB} 2026-12-02 \u{23F3}\u{FE0F} 2026-12-03 \u{1F4C5} 2026-12-04 \
             \u{2705} 2026-12-05 \u{274C} 2026-12-06 \u{1F194} abc123 \u{26D4} d1, e2 \
             \u{1F3C1} keep",
        );
        let f = &task.fields;
        assert_eq!(task.format, Format::Emoji);
        assert_eq!(task.description, "Fazer");
        assert_eq!(f.priority, Some(Priority::High));
        assert_eq!(f.repeat.as_deref(), Some("every month on the 15th"));
        assert_eq!(f.created, Some(date(2026, 12, 1)));
        assert_eq!(f.start, Some(date(2026, 12, 2)));
        assert_eq!(f.scheduled, Some(date(2026, 12, 3)));
        assert_eq!(f.due, Some(date(2026, 12, 4)));
        assert_eq!(f.completion, Some(date(2026, 12, 5)));
        assert_eq!(f.cancelled, Some(date(2026, 12, 6)));
        assert_eq!(f.id.as_deref(), Some("abc123"));
        assert_eq!(f.depends_on, ["d1", "e2"]);
        assert_eq!(f.on_completion, Some(OnCompletion::Keep));
    }

    #[test]
    fn mixed_parenthesised_unknown_and_invalid() {
        let task = one(
            "- [ ] Ler (due:: 2026-12-15) \u{23F3} 2026-12-10 [foo:: bar] [priority:: urgente] \
             [start:: 2026-02-30] `[id:: nao]` ^bloco",
        );
        assert_eq!(task.format, Format::Mixed);
        assert_eq!(task.description, "Ler [foo:: bar] `[id:: nao]`");
        assert_eq!(task.fields.due, Some(date(2026, 12, 15)));
        assert_eq!(task.fields.scheduled, Some(date(2026, 12, 10)));
        assert_eq!(task.fields.id, None);
        assert_eq!(task.block_id.as_deref(), Some("bloco"));
        assert_eq!(
            task.fields.invalid,
            [
                (FieldKey::Priority, "urgente".to_owned()),
                (FieldKey::Start, "2026-02-30".to_owned()),
            ]
        );
    }

    #[test]
    fn emoji_without_value_or_in_the_middle_is_text() {
        let task = one("- [ ] Apertar \u{1F53C} e festejar \u{2705} agora");
        assert_eq!(task.format, Format::Plain);
        assert_eq!(
            task.description,
            "Apertar \u{1F53C} e festejar \u{2705} agora"
        );
        // Tags depois da prioridade não a transformam em texto.
        let task = one("- [ ] x \u{1F53D} #casa \u{1F4C5} 2026-12-10 ^a1");
        assert_eq!(task.fields.priority, Some(Priority::Low));
    }

    #[test]
    fn tags() {
        let task = one(
            "- [ ] #trabalho/ação ver http://x.com/#anchor [[Nota#Sec]] `#cod` #123 #a2 \
             [due:: 2026-12-10] #trabalho/ação",
        );
        assert_eq!(task.tags, ["trabalho/ação", "a2"]);
    }

    #[test]
    fn code_blocks_comments_and_frontmatter_are_skipped() {
        let source = "---\n- [ ] yaml\n---\n```\n- [ ] cerca\n```\n\n    - [ ] indentado\n\n\
                      > ~~~\n> - [ ] citado\n> ~~~\n\n<!--\n- [ ] comentado\n-->\n\n\
                      - item\n\n  ```\n  - [ ] na lista\n  ```\n\n- [ ] real\n";
        let tasks = parse(source);
        let found: Vec<&str> = tasks.iter().map(|t| t.description.as_str()).collect();
        assert_eq!(found, ["real"]);
    }

    #[test]
    fn horizontal_rules_do_not_hide_tasks() {
        let source = "texto\n\n---\n- [ ] a\n---\n- [ ] b\n";
        assert_eq!(parse(source).len(), 2);
    }

    #[test]
    fn nested_subtasks_and_headings() {
        let source = "# Projeto [[Alfa]]\n\n- [ ] a\n    - [ ] b\n        - [ ] c\n    - nota\n\
                      \t\t- [ ] d\n    - [ ] e\n- [ ] f\ncontinuação\n  - [ ] g\n\nParágrafo\n\n  \
                      - [ ] h\n\n## Outra\n\n  - [ ] i\n";
        let tasks = parse(source);
        let parents: Vec<(&str, Option<usize>)> = tasks
            .iter()
            .map(|t| (t.description.as_str(), t.parent_line))
            .collect();
        let line = |name: &str| tasks.iter().find(|t| t.description == name).map(|t| t.line);
        assert_eq!(
            parents,
            [
                ("a", None),
                ("b", line("a")),
                ("c", line("b")),
                ("d", line("a")),
                ("e", line("a")),
                ("f", None),
                ("g", line("f")),
                ("h", None),
                ("i", None),
            ]
        );
        assert_eq!(tasks[0].heading.as_deref(), Some("Projeto [[Alfa]]"));
        assert_eq!(tasks[8].heading.as_deref(), Some("Outra"));
    }

    #[test]
    fn crlf_bom_accents_and_emoji_boundaries() {
        let source = "\u{feff}- [ ] ação \u{1F680} \u{1F4C5} 2026-12-15\r\n- [é] órgão\r\n\
                      \u{1F4C5}\r\n- [ ] \u{1F4C5}é";
        let tasks = parse(source);
        assert_eq!(tasks.len(), 3);
        for task in &tasks {
            assert!(source.is_char_boundary(task.range.start));
            assert!(source.is_char_boundary(task.range.end));
            assert_eq!(&source[task.range.clone()], task.raw);
            assert!(!task.raw.contains(['\r', '\n', '\u{feff}']));
        }
        assert_eq!(tasks[0].description, "ação \u{1F680}");
        assert_eq!(tasks[1].status, Status::Custom('é'));
        assert_eq!(tasks[2].line, 4);
        assert_eq!(tasks[2].format, Format::Plain);
    }

    #[test]
    fn malformed_input_does_not_panic() {
        for line in [
            "- [ ] [due:: ",
            "- [ ] (id:: ((",
            "- [ ] `aberto [due:: 2026-01-01]",
            "- [ ] \u{26D4} ,",
            "- [ ] \u{1F4C5} 2026-é",
            "- [ ] ^",
            "- [",
            "- [ ",
            "> ",
            "123456789012. [ ] x",
        ] {
            parse(line);
        }
    }
}
