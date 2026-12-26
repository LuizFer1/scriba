use super::eval::*;
use super::model::Filter;
use scriba_core::frontmatter::Value;
use scriba_core::links::NoteData;

fn row_with(path: &str, tags: &[&str], fields: &[(&str, Value)]) -> Row {
    let note = NoteData {
        frontmatter_tags: tags.iter().map(|t| t.to_string()).collect(),
        fields: fields
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
        ..NoteData::default()
    };
    Row::from_note(path, &note, FileMeta::default())
}

fn s(text: &str) -> Value {
    Value::Scalar(text.into())
}

fn row() -> Row {
    row_with(
        "Projetos/App/nota.md",
        &["a/b", "Work"],
        &[
            ("status", s("Done")),
            ("n", s("5")),
            ("due", s("2026-03-10")),
            ("done", s("true")),
            ("items", Value::List(vec!["x".into(), "Y".into()])),
            ("empty", Value::List(vec![])),
            ("map", Value::Unsupported),
        ],
    )
}

fn ev(expr: &str) -> bool {
    eval_filter(&Filter::Expr(expr.into()), &row()).unwrap()
}

fn e(text: &str) -> Filter {
    Filter::Expr(text.into())
}

#[test]
fn row_from_note_splits_path() {
    let r = row();
    assert_eq!(
        (r.name.as_str(), r.folder.as_str(), r.ext.as_str()),
        ("nota", "Projetos/App", "md")
    );
    let root = row_with("a.md", &[], &[]);
    assert_eq!(root.folder, "");
}

#[test]
fn values_are_inferred() {
    assert_eq!(row().field("n"), BaseValue::Number(5.0));
    assert_eq!(row().field("done"), BaseValue::Bool(true));
    assert!(matches!(row().field("due"), BaseValue::Date(_)));
    assert_eq!(row().field("map"), BaseValue::Null);
    assert_eq!(row().field("missing"), BaseValue::Null);
}

#[test]
fn comparison_operators() {
    assert!(ev("n == 5") && ev("n != 4") && ev("n > 4") && ev("n >= 5"));
    assert!(ev("n < 6") && ev("n <= 5") && !ev("n > 5"));
}

#[test]
fn text_ignores_case() {
    assert!(ev("status == 'done'"));
    assert!(ev("status != 'todo'"));
}

#[test]
fn dates_compare_with_dates_and_text() {
    assert!(ev("due == '2026-03-10'"));
    assert!(ev("due > '2026-03-01'"));
    assert!(ev("due < '2026-03-10T10:00'"));
}

#[test]
fn mixed_types_are_unequal_without_panic() {
    assert!(!ev("n == 'a'") && ev("n != 'a'"));
    assert!(!ev("n > 'a'") && !ev("n < 'a'"));
    assert!(!ev("done == 1"));
    assert!(!ev("items == 'x'"));
    assert!(!ev("map > 1"));
}

#[test]
fn missing_property_is_null() {
    assert!(ev("missing == null"));
    assert!(!ev("missing == 1"));
    assert!(!ev("missing"));
    assert!(ev("missing.isEmpty()"));
}

#[test]
fn logic_operators() {
    assert!(ev("n > 1 && done") && !ev("n > 9 && done"));
    assert!(ev("n > 9 || done") && ev("!(n > 9)"));
}

#[test]
fn nested_and_or_not() {
    let f = Filter::And(vec![
        e("done"),
        Filter::Or(vec![
            e("n > 9"),
            Filter::Not(vec![e("n > 9"), e("status == 'todo'")]),
        ]),
    ]);
    assert!(eval_filter(&f, &row()).unwrap());
    let f = Filter::Not(vec![e("n == 5"), e("n > 9")]);
    assert!(!eval_filter(&f, &row()).unwrap());
    assert!(eval_filter(&Filter::And(vec![]), &row()).unwrap());
    assert!(!eval_filter(&Filter::Or(vec![]), &row()).unwrap());
}

#[test]
fn nested_tags_and_folders() {
    assert!(ev("file.hasTag('a')") && ev("file.hasTag('a/b')") && ev("file.hasTag('#work')"));
    assert!(!ev("file.hasTag('a/b/c')") && !ev("file.hasTag('ab')"));
    assert!(ev("file.hasTag('zzz', 'a')"));
    assert!(ev("file.inFolder('Projetos')") && ev("file.inFolder('Projetos/App')"));
    assert!(!ev("file.inFolder('Proj')") && !ev("file.inFolder('Outra')"));
}

#[test]
fn file_properties() {
    assert!(ev("file.name == 'nota'") && ev("file.folder == 'Projetos/App'"));
    assert!(ev("file.tags.contains('a/b')"));
    assert!(ev("file.mtime == null"));
}

#[test]
fn is_empty_and_contains() {
    assert!(ev("empty.isEmpty()") && ev("missing.isEmpty()"));
    assert!(!ev("items.isEmpty()") && !ev("n.isEmpty()"));
    assert!(ev("items.contains('y')") && !ev("items.contains('z')"));
    assert!(ev("status.contains('ON')") && !ev("status.contains('x')"));
    assert!(!ev("n.contains(5)"));
}

#[test]
fn errors_are_reported() {
    let r = row();
    assert!(matches!(
        eval_filter(&e("formula.x"), &r),
        Err(EvalError::Expr(_)) | Err(EvalError::Unsupported(_))
    ));
    assert!(matches!(
        eval_filter(&e("1 +"), &r),
        Err(EvalError::Expr(_))
    ));
}
