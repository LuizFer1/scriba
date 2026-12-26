use super::eval::{BaseValue, FileMeta, Row};
use super::model::Direction;
use super::parse::{BaseErrorKind, parse};
use super::run::{run, sort_rows};
use scriba_core::frontmatter::Value;
use scriba_core::links::NoteData;

fn row(path: &str, fields: &[(&str, &str)]) -> Row {
    let note = NoteData {
        fields: fields
            .iter()
            .map(|(k, v)| (k.to_string(), Value::Scalar(v.to_string())))
            .collect(),
        ..NoteData::default()
    };
    Row::from_note(path, &note, FileMeta::default())
}

const DOC: &str = r#"filters:
  and:
    - file.inFolder("Projetos")
properties:
  prazo:
    displayName: Prazo
views:
  - type: table
    name: Ativos
    order:
      - file.name
      - status
      - prazo
      - horas
"#;

fn paths(r: &super::run::ViewResult) -> Vec<&str> {
    r.rows.iter().map(|r| r.path.as_str()).collect()
}

#[test]
fn document_example() {
    let base = parse(DOC).unwrap();
    let rows = [
        row("Projetos/b.md", &[("status", "ok"), ("horas", "3")]),
        row("Outros/c.md", &[]),
        row("Projetos/a.md", &[("prazo", "2026-01-02")]),
    ];
    let r = run(&base, 0, &rows).unwrap();
    let labels: Vec<_> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["file.name", "status", "Prazo", "horas"]);
    let editable: Vec<_> = r.columns.iter().map(|c| c.editable).collect();
    assert_eq!(editable, [false, true, true, true]);
    assert_eq!(paths(&r), ["Projetos/a.md", "Projetos/b.md"]);
    assert_eq!(r.rows[1].cells[0], BaseValue::Text("b".into()));
    assert_eq!(r.rows[1].cells[3], BaseValue::Number(3.0));
    assert!(!r.drawn_as_table);
}

#[test]
fn stable_sort_with_empty_last_in_both_directions() {
    let text = "views:\n  - type: table\n    name: v\n    order: [n]\n    sort:\n      - property: n\n        direction: DESC\n";
    let base = parse(text).unwrap();
    let rows = [
        row("d.md", &[]),
        row("b.md", &[("n", "1")]),
        row("c.md", &[("n", "2")]),
        row("a.md", &[]),
        row("e.md", &[("n", "1")]),
    ];
    let r = run(&base, 0, &rows).unwrap();
    assert_eq!(paths(&r), ["c.md", "b.md", "e.md", "a.md", "d.md"]);
}

#[test]
fn sort_rows_by_column() {
    let base = parse(DOC).unwrap();
    let rows = [
        row("Projetos/a.md", &[("horas", "5")]),
        row("Projetos/b.md", &[]),
        row("Projetos/c.md", &[("horas", "2")]),
    ];
    let mut r = run(&base, 0, &rows).unwrap();
    sort_rows(&mut r, 3, Direction::Desc);
    assert_eq!(
        paths(&r),
        ["Projetos/a.md", "Projetos/c.md", "Projetos/b.md"]
    );
    sort_rows(&mut r, 3, Direction::Asc);
    assert_eq!(
        paths(&r),
        ["Projetos/c.md", "Projetos/a.md", "Projetos/b.md"]
    );
    sort_rows(&mut r, 99, Direction::Asc);
    assert_eq!(r.rows.len(), 3);
}

#[test]
fn unknown_filter_is_error() {
    let base = parse("filters: foo.bar()\nviews:\n  - type: table\n    name: v\n").unwrap();
    let err = run(&base, 0, &[row("a.md", &[])]).unwrap_err();
    assert!(
        matches!(&err.kind, BaseErrorKind::Unsupported(t) if t.contains(".bar")),
        "{err:?}"
    );
    assert!(run(&base, 5, &[]).is_err());
}

#[test]
fn limit_applies_after_sort() {
    let base = parse("views:\n  - type: table\n    name: v\n    limit: 2\n").unwrap();
    let rows = [row("c.md", &[]), row("a.md", &[]), row("b.md", &[])];
    let r = run(&base, 0, &rows).unwrap();
    assert_eq!(paths(&r), ["a.md", "b.md"]);
    assert_eq!(r.columns.len(), 1);
}

#[test]
fn cards_view_is_drawn_as_table() {
    let base = parse("views:\n  - type: cards\n    name: v\n").unwrap();
    assert!(run(&base, 0, &[row("a.md", &[])]).unwrap().drawn_as_table);
}

#[test]
fn ten_thousand_rows_run() {
    let base = parse("views:\n  - type: table\n    name: v\n    order: [n]\n    sort:\n      - property: n\n        direction: ASC\n").unwrap();
    let rows: Vec<Row> = (0..10_000)
        .map(|i| row(&format!("n{i}.md"), &[("n", &(i % 97).to_string())]))
        .collect();
    assert_eq!(run(&base, 0, &rows).unwrap().rows.len(), 10_000);
}

#[test]
fn mixed_types_sort_is_total_and_input_order_independent() {
    let text = "views:\n  - type: table\n    name: v\n    order: [n]\n    sort:\n      - property: n\n        direction: ASC\n";
    let base = parse(text).unwrap();
    let vals = [
        "1",
        "x",
        "2026-01-02",
        "NaN",
        "3",
        "abc",
        "2025-05-05",
        "-4",
    ];
    let mut rows: Vec<Row> = (0..30)
        .map(|i| row(&format!("r{i:02}.md"), &[("n", vals[i % vals.len()])]))
        .collect();
    let first = run(&base, 0, &rows).unwrap();
    rows.reverse();
    let second = run(&base, 0, &rows).unwrap();
    assert_eq!(first, second);
    let mut a = first.clone();
    let mut b = second.clone();
    b.rows.reverse();
    sort_rows(&mut a, 0, Direction::Desc);
    sort_rows(&mut b, 0, Direction::Desc);
    assert_eq!(a, b);
}

#[test]
fn view_filters_intersect_global_ones() {
    let text = "filters: file.inFolder(\"P\")\nviews:\n  - type: table\n    name: v\n    filters: file.hasTag(\"x\")\n";
    let base = parse(text).unwrap();
    let r = run(&base, 0, &[row("P/a.md", &[]), row("Q/b.md", &[])]);
    assert!(r.is_ok());
    let text = "filters: file.inFolder(\"P\")\nviews:\n  - type: table\n    name: v\n    filters: file.inFolder(\"P/s\")\n";
    let base = parse(text).unwrap();
    let rows = [
        row("P/a.md", &[]),
        row("P/s/b.md", &[]),
        row("Q/s/c.md", &[]),
    ];
    assert_eq!(paths(&run(&base, 0, &rows).unwrap()), ["P/s/b.md"]);
}

#[test]
fn formula_columns_and_other_views_are_errors() {
    let base = parse("views:\n  - type: table\n    name: v\n    order: [formula.x]\n").unwrap();
    assert!(run(&base, 0, &[row("a.md", &[])]).is_err());
    let base = parse("views:\n  - type: map\n    name: v\n").unwrap();
    assert!(run(&base, 0, &[]).is_err());
}

#[test]
fn unknown_file_fields_in_order_or_sort_are_errors() {
    for yaml in [
        "views:\n  - type: table\n    name: v\n    order: [file.backlinks]\n",
        "views:\n  - type: table\n    name: v\n    sort:\n      - property: file.basename\n        direction: ASC\n",
    ] {
        let base = parse(yaml).unwrap();
        assert!(run(&base, 0, &[row("a.md", &[])]).is_err(), "{yaml}");
    }
    let base = parse("views:\n  - type: table\n    name: v\n    order: [file.size]\n").unwrap();
    assert!(run(&base, 0, &[row("a.md", &[])]).is_ok());
}

#[test]
fn unsupported_filter_errors_even_without_rows() {
    let base = parse("filters: foo.bar()\nviews:\n  - type: table\n    name: v\n").unwrap();
    assert!(run(&base, 0, &[]).is_err());
}
