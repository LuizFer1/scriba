use super::*;

fn p(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

fn found(notes: &[(&str, &str)], query: &str) -> Vec<String> {
    let mut index = SearchIndex::default();
    for (path, content) in notes {
        index.update(&p(path), content);
    }
    index
        .search(query, 50, |_| true)
        .iter()
        .map(|h| h.path.to_string())
        .collect()
}

const NOTES: &[(&str, &str)] = &[
    ("a.md", "gato preto\n"),
    ("b.md", "gato branco #pet\n"),
    ("dir/c.md", "cachorro\n"),
];

#[test]
fn exclusion_alone_returns_the_remaining_notes() {
    assert_eq!(found(NOTES, "-preto"), ["b.md", "dir/c.md"]);
    let index = {
        let mut i = SearchIndex::default();
        i.update(&p("n.md"), "\nprimeira\n");
        i
    };
    let hit = &index.search("-zzz", 5, |_| true)[0];
    assert_eq!(
        (hit.rank, hit.line, hit.snippet.as_str()),
        (MatchRank::Body, 2, "primeira")
    );
}

#[test]
fn exclusion_combines_with_terms_phrases_and_filters() {
    assert_eq!(found(NOTES, "gato -preto"), ["b.md"]);
    assert_eq!(found(NOTES, "\"gato b\" -branco"), Vec::<String>::new());
    assert_eq!(found(NOTES, "gato -tag:pet"), ["a.md"]);
    assert_eq!(found(NOTES, "-path:dir"), ["a.md", "b.md"]);
    assert_eq!(found(NOTES, "gato tag:pet -preto"), ["b.md"]);
}

#[test]
fn lone_dash_is_ignored_and_quoted_dash_is_text() {
    assert_eq!(found(NOTES, "gato -"), ["a.md", "b.md"]);
    assert!(found(NOTES, "-").is_empty());
    assert_eq!(found(&[("x.md", "um -x aqui")], "\"-x\""), ["x.md"]);
}

#[test]
fn exclusion_folds_case_and_accents_and_checks_the_title() {
    assert_eq!(found(&[("a.md", "ação"), ("b.md", "x")], "-ACAO"), ["b.md"]);
    assert_eq!(
        found(
            &[("Rascunho.md", "texto"), ("b.md", "texto")],
            "texto -rascunho"
        ),
        ["b.md"]
    );
}
