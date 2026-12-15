use super::*;

fn contents(source: &str) -> Vec<(String, InlineStyle)> {
    analyze(source)
        .iter()
        .flat_map(|block| block.segments.clone())
        .filter(|segment| segment.role == Role::Content)
        .map(|segment| (source[segment.range].to_owned(), segment.style))
        .collect()
}

#[test]
fn highlight_content_is_styled_and_its_markers_hide() {
    let source = "a ==b== c";
    let block = &analyze(source)[0];
    assert_eq!(DisplayText::build(source, block, false).text, "a b c");
    assert_eq!(DisplayText::build(source, block, true).text, source);
    let found = contents(source);
    assert_eq!(found[1].0, "b");
    assert!(found[1].1.highlight && !found[0].1.highlight && !found[2].1.highlight);
}

#[test]
fn an_inline_comment_is_styled_as_comment() {
    let source = "a %%nota%% b";
    let found = contents(source);
    assert_eq!(found[1].0, "nota");
    assert!(found[1].1.comment);
    let block = &analyze(source)[0];
    assert_eq!(DisplayText::build(source, block, false).text, "a nota b");
}

#[test]
fn marks_inside_inline_code_stay_text() {
    let source = "`==x==` e `%%y%%`";
    let found = contents(source);
    assert_eq!(found[0].0, "==x==");
    assert!(found.iter().all(|(_, s)| !s.highlight && !s.comment));
}

#[test]
fn inline_spans_report_highlight_and_comment() {
    let source = "==a== %%b%%";
    let spans = inline_spans(source);
    let find = |kind| spans.iter().find(|s| s.kind == kind).expect("span");
    let highlight = find(SpanKind::Highlight);
    assert_eq!(highlight.range, 0..5);
    assert_eq!(&source[highlight.content.clone()], "a");
    let comment = find(SpanKind::Comment);
    assert_eq!(&source[comment.content.clone()], "b");
}
