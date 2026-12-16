use super::super::complete::*;

fn ctx(text: &str) -> Option<CompletionContext> {
    let cursor = text.find('¦').expect("cursor marker");
    completion_context(&text.replacen('¦', "", 1), cursor)
}

fn note(query: &str, replace: std::ops::Range<usize>) -> Option<CompletionContext> {
    Some(CompletionContext {
        kind: CompletionKind::Note,
        query: query.into(),
        replace,
    })
}

#[test]
fn opens_with_and_without_text() {
    assert_eq!(ctx("[[¦"), note("", 0..2));
    assert_eq!(ctx("[[ab¦"), note("ab", 0..4));
}

#[test]
fn heading_and_block() {
    let c = ctx("[[nota#tit¦").unwrap();
    assert_eq!(
        c.kind,
        CompletionKind::Heading {
            note: "nota".into()
        }
    );
    assert_eq!(c.query, "tit");
    let c = ctx("[[nota#^dec¦").unwrap();
    assert_eq!(
        c.kind,
        CompletionKind::Block {
            note: "nota".into()
        }
    );
    assert_eq!(c.query, "dec");
    let c = ctx("[[nota#¦").unwrap();
    assert_eq!(
        c.kind,
        CompletionKind::Heading {
            note: "nota".into()
        }
    );
    assert_eq!(c.query, "");
    let c = ctx("[[nota#^¦").unwrap();
    assert_eq!(
        c.kind,
        CompletionKind::Block {
            note: "nota".into()
        }
    );
    assert_eq!(c.query, "");
    let c = ctx("[[#tit¦").unwrap();
    assert_eq!(
        c.kind,
        CompletionKind::Heading {
            note: String::new()
        }
    );
    assert_eq!(c.query, "tit");
}

#[test]
fn none_after_pipe_or_closed_link() {
    assert_eq!(ctx("[[nota|¦"), None);
    assert_eq!(ctx("[[a]] b¦"), None);
    assert_eq!(ctx("sem link¦"), None);
    assert_eq!(ctx("[[a\nb¦"), None);
}

#[test]
fn none_inside_code() {
    assert_eq!(ctx("`[[ab¦`"), None);
    assert_eq!(ctx("```\n[[ab¦\n```"), None);
    assert_eq!(ctx("```\n[[ab¦"), None);
    assert_eq!(ctx("`[[` x¦"), None);
    assert_eq!(ctx("[[a `b¦`"), None);
}

#[test]
fn replace_includes_existing_close() {
    let c = ctx("[[ab¦cd]] fim").unwrap();
    assert_eq!(c.replace, 0..8);
    assert_eq!(c.query, "ab");
    let c = ctx("antes [[ab¦]] depois").unwrap();
    assert_eq!(c.replace, 6..12);
    assert_eq!(ctx("[[ab¦cd|al]]").unwrap().replace, 0..4);
    let c = ctx("[[ab¦ e [[x]]").unwrap();
    assert_eq!(c.replace, 0..4);
}

#[test]
fn embed_keeps_bang_outside_replace() {
    let c = ctx("![[x¦]]").unwrap();
    assert_eq!(c.replace, 1..6);
}

#[test]
fn multibyte_offsets() {
    let c = ctx("é 😀 [[ação¦]]").unwrap();
    assert_eq!(c.query, "ação");
    assert_eq!(c.replace, 8..18);
    assert_eq!(completion_context("é[[", 1), None);
}
