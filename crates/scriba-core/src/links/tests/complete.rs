use super::super::LinkIndex;
use super::super::complete::*;
use crate::vault::VaultPath;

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

fn paths(names: &[&str]) -> Vec<VaultPath> {
    names.iter().map(|n| VaultPath::new(n).unwrap()).collect()
}

fn suggestion_index(notes: &[VaultPath]) -> LinkIndex {
    let mut index = LinkIndex::default();
    for path in notes {
        let content = if path.as_str() == "Outra.md" {
            "---\naliases: [Atlas Beta]\n---\n"
        } else {
            ""
        };
        index.update_note(path, content);
    }
    index
}

#[test]
fn suggests_notes_by_name_and_alias() {
    let files = paths(&["Projeto Atlas.md", "Outra.md", "img.png"]);
    let index = suggestion_index(&files);
    for q in ["atl", "ATL"] {
        let found = suggest_notes(&index, &files, q, 10);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].path.as_str(), "Projeto Atlas.md");
        assert_eq!(found[0].alias, None);
    }
    let found = suggest_notes(&index, &files, "beta", 10);
    assert_eq!(found[0].path.as_str(), "Outra.md");
    assert_eq!(found[0].alias.as_deref(), Some("Atlas Beta"));
}

#[test]
fn suggestions_respect_limit_and_skip_attachments() {
    let files = paths(&["a.md", "b.md", "c.md", "a.png"]);
    let index = suggestion_index(&files);
    assert_eq!(suggest_notes(&index, &files, "", 2).len(), 2);
    let all = suggest_notes(&index, &files, "a", 10);
    assert!(all.iter().all(|s| s.path.is_note()));
}

#[test]
fn suggests_headings_outside_code_and_frontmatter() {
    let text = "---\n# dec\n---\n# Decisões\n```\n# x\n```\n## Outro\n";
    assert_eq!(
        suggest_headings(text, "dec"),
        vec![(1, "Decisões".to_owned())]
    );
    assert!(suggest_headings(text, "x").is_empty());
    assert_eq!(suggest_headings(text, "").len(), 2);
}

#[test]
fn suggests_blocks_by_the_start_of_their_text() {
    let text = "# T\n\nDecidimos lançar na sexta.\n\nOutro parágrafo\n";
    let found = suggest_blocks(text, "decid");
    assert_eq!(found.len(), 1);
    assert!(found[0].text.starts_with("Decidimos lançar"));
    assert_eq!(suggest_blocks(text, "").len(), 2);
}

#[test]
fn a_caret_after_the_hash_is_a_block_context() {
    let found = ctx("[[nota#^dec¦").unwrap();
    assert_eq!(
        found.kind,
        CompletionKind::Block {
            note: "nota".into()
        }
    );
    assert_eq!(found.query, "dec");
}
