use super::*;

/// Aplica as edições de `others` e devolve o conteúdo de `path`.
fn merged(notes: &[(&str, &str)], from: &str, into: &str, path: &str) -> String {
    let edits = index(notes).merge_edits(&p(from), &p(into));
    let content = notes.iter().find(|(n, _)| *n == path).unwrap().1;
    match edits.others.iter().find(|e| e.path == p(path)) {
        Some(e) => apply_edits(content, &e.edits).unwrap(),
        None => content.to_owned(),
    }
}

fn link(text: &str) -> String {
    merged(
        &[("A.md", ""), ("B.md", ""), ("C.md", text)],
        "A.md",
        "B.md",
        "C.md",
    )
}

#[test]
fn wiki_links_keep_alias_fragment_and_embed() {
    assert_eq!(link("[[A]]"), "[[B]]");
    assert_eq!(link("[[A|apelido]]"), "[[B|apelido]]");
    assert_eq!(link("[[A#Título]]"), "[[B#Título]]");
    assert_eq!(link("[[A#^id]]"), "[[B#^id]]");
    assert_eq!(link("![[A]]"), "![[B]]");
}

#[test]
fn markdown_link_is_retargeted() {
    assert_eq!(link("[x](A.md)"), "[x](B.md)");
}

#[test]
fn alias_link_points_to_into_keeping_the_text() {
    let notes = [
        ("A.md", "---\naliases: [apelido]\n---\n"),
        ("B.md", ""),
        ("C.md", "[[apelido]]"),
    ];
    assert_eq!(merged(&notes, "A.md", "B.md", "C.md"), "[[B|apelido]]");
}

#[test]
fn into_linking_to_from_is_edited() {
    let notes = [("A.md", ""), ("B.md", "veja [[A]]")];
    assert_eq!(merged(&notes, "A.md", "B.md", "B.md"), "veja [[B]]");
}

#[test]
fn body_relative_links_follow_into_folder() {
    let notes = [("x/A.md", "[r](../y.md)"), ("z/w/B.md", ""), ("y.md", "")];
    let edits = index(&notes).merge_edits(&p("x/A.md"), &p("z/w/B.md"));
    assert_eq!(
        apply_edits("[r](../y.md)", &edits.body).unwrap(),
        "[r](../../y.md)"
    );
}

#[test]
fn unrelated_notes_do_not_appear() {
    let notes = [("A.md", ""), ("B.md", ""), ("C.md", "[[B]]")];
    let edits = index(&notes).merge_edits(&p("A.md"), &p("B.md"));
    assert!(edits.others.is_empty() && edits.body.is_empty());
}
