//! O teto do que um plugin mostra.

use scriba_community::content::{MAX_BYTES, MAX_LINES, fit};
use scriba_plugin_api::{Content, Item, Part};

#[test]
fn what_fits_stays_whole() {
    let content = Content::markdown("# a\n\nb").with(Part::button("x", "X"));
    assert_eq!(fit(content.clone()), (content, false));
    let full = Content::text("a\n".repeat(MAX_LINES - 1) + "a");
    assert_eq!(fit(full.clone()), (full, false));
}

#[test]
fn a_long_text_is_cut_at_a_line_and_says_so() {
    let (content, cut) = fit(Content::text("a\n".repeat(MAX_LINES * 2)).with(Part::text("fim")));
    assert!(cut);
    assert_eq!(content, Content::text("a\n".repeat(MAX_LINES).trim_end()));
    let (content, cut) = fit(Content::text("é".repeat(MAX_BYTES)));
    let [Part::Text { text, .. }] = &content.parts[..] else {
        panic!("{content:?}")
    };
    assert!(cut && text.len() <= MAX_BYTES && text.len() + 2 > MAX_BYTES);
}

#[test]
fn a_list_a_table_and_the_parts_are_cut_together() {
    let items = |count: usize| Part::List {
        items: vec![Item::new("a"); count],
    };
    let rows = |count: usize| Part::Table {
        columns: vec!["c".into()],
        rows: vec![vec!["a".into()]; count],
    };
    let content = Content::default()
        .with(items(MAX_LINES - 11))
        .with(rows(50))
        .with(items(1));
    let (content, cut) = fit(content);
    assert!(cut);
    // O cabeçalho da tabela também é uma linha.
    assert_eq!(
        content,
        Content::default()
            .with(items(MAX_LINES - 11))
            .with(rows(10))
    );
    let buttons = Content {
        parts: vec![Part::button("x", "X"); MAX_LINES + 5],
    };
    let (content, cut) = fit(buttons);
    assert!(cut && content.parts.len() == MAX_LINES);
    // Uma linha com células demais pesa pelos bytes.
    let wide = Part::Table {
        columns: vec![],
        rows: vec![vec![String::new(); MAX_BYTES + 1]],
    };
    let (content, cut) = fit(Content::default().with(wide));
    assert!(cut && content == Content::default());
}

#[test]
fn a_drawing_or_a_field_is_never_half() {
    let svg = "a".repeat(MAX_BYTES + 1);
    let (content, cut) = fit(Content::svg(svg, "x").with(Part::text("fim")));
    assert!(cut);
    assert_eq!(content, Content::default());
}
