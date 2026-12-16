use super::*;
use crate::links::apply_edits;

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

#[test]
fn a_paragraph_id_marks_every_line_of_the_paragraph() {
    let text = "antes\n\num\ndois\ntrês ^par\n\ndepois\n";
    assert_eq!(
        &text[block_range(text, "PAR").unwrap()],
        "um\ndois\ntrês ^par"
    );
}

#[test]
fn a_list_item_id_marks_the_item_and_its_children() {
    let text = "- a ^item\n  - filho\n    mais\n- b\n";
    assert_eq!(
        &text[block_range(text, "item").unwrap()],
        "- a ^item\n  - filho\n    mais"
    );
}

#[test]
fn an_id_on_its_own_line_marks_the_structure_before_it() {
    let table = "texto\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n^tab\n\nfim";
    assert_eq!(
        &table[block_range(table, "tab").unwrap()],
        "| a | b |\n|---|---|\n| 1 | 2 |"
    );
    let quote = "> [!note]\n> corpo\n\n^cit\n";
    assert_eq!(
        &quote[block_range(quote, "cit").unwrap()],
        "> [!note]\n> corpo"
    );
}

#[test]
fn ids_in_code_or_invalid_find_nothing() {
    assert_eq!(block_range("```\ntexto ^id\n```\n", "id"), None);
    assert_eq!(block_range("---\na: x ^id\n---\ncorpo\n", "id"), None);
    assert_eq!(block_range("texto ^a_b\n", "a_b"), None);
    assert_eq!(block_range("texto ^\n", ""), None);
}

#[test]
fn blocks_list_paragraphs_and_items() {
    let text = "---\nk: v\n---\n# T\n\num texto ^p1\ncontinua\n\n- item ^i1\n  - filho\n1. outro\n\n```\ncódigo\n```\n";
    let found = blocks(text);
    let summary: Vec<_> = found
        .iter()
        .map(|b| (b.id.as_deref(), b.text.as_str()))
        .collect();
    assert_eq!(
        summary,
        [
            (None, "um texto"),
            (Some("i1"), "item"),
            (None, "filho"),
            (None, "outro")
        ]
    );
    assert_eq!(&text[found[0].range.clone()], "um texto ^p1\ncontinua");
}

#[test]
fn add_block_id_ends_the_last_line_of_a_paragraph_keeping_eol() {
    for eol in ["\n", "\r\n"] {
        let text = format!("# T{eol}{eol}um{eol}dois{eol}{eol}fim{eol}");
        let block = &blocks(&text)[0];
        let (edit, id) = add_block_id(&text, block).unwrap();
        assert_eq!(id.len(), 6);
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        );
        let out = apply_edits(&text, &[edit]).unwrap();
        assert_eq!(
            out,
            format!("# T{eol}{eol}um{eol}dois ^{id}{eol}{eol}fim{eol}")
        );
        assert_eq!(
            &out[block_range(&out, &id).unwrap()],
            format!("um{eol}dois ^{id}")
        );
    }
}

#[test]
fn add_block_id_skips_blocks_that_have_one_and_avoids_existing_ids() {
    let text = "um ^abc123\n\ndois\n";
    let found = blocks(text);
    assert!(add_block_id(text, &found[0]).is_none());
    let (_, id) = add_block_id(text, &found[1]).unwrap();
    assert_ne!(id, "abc123");
}

#[test]
fn add_block_id_puts_a_table_id_on_its_own_line() {
    let text = "| a | b |\n|---|---|\n| 1 | 2 |\n\nfim\n";
    let table = BlockInfo {
        id: None,
        range: 0..text.find("\n\nfim").unwrap(),
        id_at: 0,
        text: String::new(),
    };
    let (edit, id) = add_block_id(text, &table).unwrap();
    let out = apply_edits(text, &[edit]).unwrap();
    assert_eq!(
        out,
        format!("| a | b |\n|---|---|\n| 1 | 2 |\n\n^{id}\n\nfim\n")
    );
    assert_eq!(
        &out[block_range(&out, &id).unwrap()],
        "| a | b |\n|---|---|\n| 1 | 2 |"
    );
}

#[test]
fn add_block_id_puts_a_list_item_id_on_the_item_line() {
    for text in ["- pai\n  - filho\n\nfim\n", "- item\n  continua\n\nfim\n"] {
        let block = &blocks(text)[0];
        let (edit, id) = add_block_id(text, block).unwrap();
        let out = apply_edits(text, &[edit]).unwrap();
        let first = text.lines().next().unwrap();
        assert!(out.starts_with(&format!("{first} ^{id}\n")));
        assert_eq!(blocks(&out)[0].id.as_deref(), Some(id.as_str()));
        assert_eq!(
            &out[block_range(&out, &id).unwrap()],
            format!(
                "{first} ^{id}{}",
                &text[first.len()..text.find("\n\n").unwrap()]
            )
        );
    }
}

#[test]
fn add_block_id_uses_the_files_line_ending_for_a_structure() {
    let text = "| a |\r\n|---|\r\nfim";
    let table = BlockInfo {
        id: None,
        range: 0..12,
        id_at: 0,
        text: String::new(),
    };
    let (edit, id) = add_block_id(text, &table).unwrap();
    let out = apply_edits(text, &[edit]).unwrap();
    assert_eq!(out, format!("| a |\r\n|---|\r\n\r\n^{id}\r\nfim"));
}
