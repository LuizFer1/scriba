use super::callouts::{CalloutFold, CalloutKind, parse_header};
use super::{DisplayText, Unit, UnitKind, units};

fn kind(line: &str) -> Option<CalloutKind> {
    parse_header(line).map(|header| header.kind)
}

#[test]
fn every_type_and_alias_maps_to_its_group() {
    use CalloutKind::*;
    let groups = [
        (Note, &["note"][..]),
        (Abstract, &["abstract", "summary", "tldr"]),
        (Info, &["info"]),
        (Todo, &["todo"]),
        (Tip, &["tip", "hint", "important"]),
        (Success, &["success", "check", "done"]),
        (Question, &["question", "help", "faq"]),
        (Warning, &["warning", "caution", "attention"]),
        (Failure, &["failure", "fail", "missing"]),
        (Danger, &["danger", "error"]),
        (Bug, &["bug"]),
        (Example, &["example"]),
        (Quote, &["quote", "cite"]),
    ];
    for (expected, names) in groups {
        for name in names {
            assert_eq!(kind(&format!("> [!{name}]")), Some(expected), "{name}");
        }
    }
}

#[test]
fn type_ignores_case_and_unknown_becomes_note() {
    assert_eq!(kind("> [!TIP]"), Some(CalloutKind::Tip));
    assert_eq!(kind("> [!Cite]"), Some(CalloutKind::Quote));
    assert_eq!(kind("> [!foo]"), Some(CalloutKind::Note));
}

#[test]
fn fold_marker_and_title_ranges() {
    let line = "> [!WARNING]- Atenção";
    let header = parse_header(line).unwrap();
    assert_eq!(header.kind, CalloutKind::Warning);
    assert_eq!(header.fold, CalloutFold::Closed);
    assert_eq!(&line[header.title], "Atenção");
    assert_eq!(&line[header.marker], "[!WARNING]-");
    let open = parse_header("> [!note]+ T").unwrap();
    assert_eq!(open.fold, CalloutFold::Open);
}

#[test]
fn title_is_optional_and_keeps_formatting() {
    let header = parse_header("> [!note]").unwrap();
    assert_eq!(header.fold, CalloutFold::Open);
    assert!(header.title.is_empty());
    let line = ">   [!tip]  **bold** and `code`  ";
    let header = parse_header(line).unwrap();
    assert_eq!(&line[header.title], "**bold** and `code`");
}

#[test]
fn nested_quote_prefix_counts() {
    assert_eq!(kind("> > [!bug] x"), Some(CalloutKind::Bug));
}

#[test]
fn non_callouts_are_rejected() {
    assert_eq!(kind("[!note]"), None);
    assert_eq!(kind("> text [!note]"), None);
    assert_eq!(kind("> [!note"), None);
    assert_eq!(kind("> [ !note]"), None);
    assert_eq!(kind("> [!]"), None);
    assert_eq!(kind("> [!a b]"), None);
}

fn parts(source: &str) -> Vec<Unit> {
    let units = units(source);
    let mut end = 0;
    for unit in &units {
        assert_eq!(unit.range.start, end, "{source:?}");
        end = unit.range.end;
    }
    assert_eq!(end, source.len(), "{source:?}");
    units
}

fn shown(source: &str, unit: &Unit) -> String {
    DisplayText::for_unit(source, unit, false).text
}

#[test]
fn callout_line_is_its_own_unit() {
    let source = "> [!warning]- Atenção\n> Renomear fora do app\n";
    let units = parts(source);
    assert_eq!(units.len(), 3);
    assert!(matches!(units[0].kind, UnitKind::CalloutTitle(_)));
    assert_eq!(units[0].callout, Some(CalloutKind::Warning));
    assert_eq!(units[1].kind, UnitKind::Paragraph);
    assert_eq!(units[1].callout, Some(CalloutKind::Warning));
    assert_eq!(shown(source, &units[0]), "Atenção");
    assert_eq!(units[2].callout, None);
}

#[test]
fn nested_callout_marks_inner_units() {
    let source = "> [!note]\n> a\n> > [!bug] b\n> > c\n>\n> d\n\nplain\n";
    let units = parts(source);
    let found: Vec<_> = units.iter().map(|unit| unit.callout).collect();
    use CalloutKind::*;
    assert_eq!(
        &found[..6],
        &[
            Some(Note),
            Some(Note),
            Some(Bug),
            Some(Bug),
            Some(Note),
            Some(Note)
        ]
    );
    assert!(found[6..].iter().all(Option::is_none));
}

#[test]
fn plain_quote_is_unchanged() {
    let units = parts("> a\n> b\n");
    assert_eq!(units[0].kind, UnitKind::Paragraph);
    assert!(units.iter().all(|unit| unit.callout.is_none()));
}
