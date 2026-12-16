use super::*;

#[test]
fn a_fragment_finds_its_section_or_block() {
    let text = "# A\num\n## B\ndois ^id\n```\n# não\n```\n# C\n";
    assert_eq!(
        &text[section(text, "b").unwrap()],
        "## B\ndois ^id\n```\n# não\n```\n"
    );
    assert_eq!(
        &text[section(text, "A#B").unwrap()].lines().next(),
        &Some("## B")
    );
    assert_eq!(&text[section(text, "^id").unwrap()], "dois ^id");
    assert_eq!(section(text, "não"), None);
}

#[test]
fn embeds_leave_the_frontmatter_out() {
    assert_eq!(without_frontmatter("---\r\na: 1\r\n---\r\ncorpo"), "corpo");
    assert_eq!(without_frontmatter("---\nsem fim"), "---\nsem fim");
    assert_eq!(without_frontmatter("texto"), "texto");
}

#[test]
fn a_block_id_is_a_caret_word_at_the_end_of_the_line() {
    assert_eq!(block_id("texto ^abc-1"), Some(6..12));
    assert_eq!(block_id("^abc"), Some(0..4));
    assert_eq!(block_id("x^abc"), None);
    assert_eq!(block_id("^a_b"), None);
    assert_eq!(block_id("^"), None);
}
