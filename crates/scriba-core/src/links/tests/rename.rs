use super::*;

/// Aplica as edições, repete a movimentação no índice e confere que todo link
/// resolvido continua apontando para o mesmo arquivo. Devolve os conteúdos.
fn rename(notes: &[(&str, &str)], moves: &[(&str, &str)]) -> Vec<(String, String)> {
    let before = index(notes);
    let moves: Vec<_> = moves.iter().map(|(a, b)| (p(a), p(b))).collect();
    let moved = |path: &VaultPath| {
        moves
            .iter()
            .find(|(old, _)| old == path)
            .map_or_else(|| path.clone(), |(_, new)| new.clone())
    };
    let edits = before.rename_edits(&moves);
    let after_notes: Vec<(String, String)> = notes
        .iter()
        .map(|(path, content)| {
            let path = moved(&p(path));
            let content = match edits.iter().find(|e| e.path == path) {
                Some(e) => apply_edits(content, &e.edits).unwrap(),
                None => (*content).to_owned(),
            };
            (path.to_string(), content)
        })
        .collect();
    let refs: Vec<_> = after_notes
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let after = index(&refs);
    for (path, _) in notes {
        let old: Vec<_> = before
            .outgoing(&p(path))
            .into_iter()
            .map(|o| o.resolved.map(|r| moved(&r)))
            .collect();
        let new: Vec<_> = after
            .outgoing(&moved(&p(path)))
            .into_iter()
            .map(|o| o.resolved)
            .collect();
        assert_eq!(old.len(), new.len(), "{path}");
        for (old, new) in old.iter().zip(&new) {
            if old.is_some() {
                assert_eq!(old, new, "{path}: {after_notes:?}");
            }
        }
    }
    after_notes
}

fn content<'a>(notes: &'a [(String, String)], path: &str) -> &'a str {
    &notes.iter().find(|(p, _)| p == path).unwrap().1
}

#[test]
fn rename_keeps_alias_fragment_embed_and_style() {
    let source = "[[Velha]] [[velha|x]] ![[Velha#T]] [[Velha.md#^b]] [m](Velha.md#T) [[Outra]]";
    let result = rename(
        &[("s.md", source), ("Velha.md", ""), ("Outra.md", "")],
        &[("Velha.md", "Nova Nota.md")],
    );
    assert_eq!(
        content(&result, "s.md"),
        "[[Nova Nota]] [[Nova Nota|x]] ![[Nova Nota#T]] [[Nova Nota.md#^b]] \
         [m](Nova%20Nota.md#T) [[Outra]]"
    );
}

#[test]
fn rename_uses_a_folder_prefix_only_when_needed() {
    let result = rename(
        &[
            ("s.md", "[[a]] [[p/a]] [[z/p/a]]"),
            ("z/p/a.md", ""),
            ("b.md", ""),
        ],
        &[("z/p/a.md", "z/p/b.md")],
    );
    assert_eq!(content(&result, "s.md"), "[[p/b]] [[p/b]] [[z/p/b]]");
}

#[test]
fn rename_fixes_links_to_other_notes_that_would_be_shadowed() {
    let result = rename(
        &[("s.md", "[[B]]"), ("x/B.md", ""), ("A.md", "")],
        &[("A.md", "B.md")],
    );
    assert_eq!(content(&result, "s.md"), "[[x/B]]");
}

#[test]
fn moving_a_note_updates_its_own_relative_links() {
    let result = rename(
        &[
            (
                "a/n.md",
                "[o](o.md) [r](../r.md) ![i](./i.png) [[#Eu]] [[n]]",
            ),
            ("a/o.md", "[n](n.md) [n](./n.md) [[a/n]]"),
            ("r.md", "[n](a/n.md)"),
            ("a/i.png", ""),
        ],
        &[("a/n.md", "b/c/n.md")],
    );
    assert_eq!(
        content(&result, "b/c/n.md"),
        "[o](../../a/o.md) [r](../../r.md) ![i](../../a/i.png) [[#Eu]] [[n]]"
    );
    assert_eq!(
        content(&result, "a/o.md"),
        "[n](../b/c/n.md) [n](../b/c/n.md) [[b/c/n]]"
    );
    assert_eq!(content(&result, "r.md"), "[n](b/c/n.md)");
}

#[test]
fn renaming_an_aliased_link_target_keeps_the_text() {
    // O apelido continua valendo: nada muda.
    let result = rename(
        &[("s.md", "[[Ap]]"), ("a.md", "---\naliases: [Ap]\n---\n")],
        &[("a.md", "b.md")],
    );
    assert_eq!(content(&result, "s.md"), "[[Ap]]");
    // O novo nome de outra nota toma o apelido: o texto exibido é preservado.
    let result = rename(
        &[
            ("s.md", "[[Ap]]\n\n| [[Ap]] |\n|---|\n"),
            ("a.md", "---\naliases: [Ap]\n---\n"),
            ("c.md", ""),
        ],
        &[("c.md", "Ap.md")],
    );
    assert_eq!(
        content(&result, "s.md"),
        "[[a|Ap]]\n\n| [[a\\|Ap]] |\n|---|\n"
    );
}

#[test]
fn folder_move_is_a_batch_of_renames() {
    let result = rename(
        &[
            ("s.md", "[[f/a]] [[b]] ![[f/i.png]] [x](f/a.md)"),
            ("f/a.md", "[b](b.md) [[b]]"),
            ("f/b.md", ""),
            ("f/i.png", ""),
        ],
        &[
            ("f/a.md", "g/a.md"),
            ("f/b.md", "g/b.md"),
            ("f/i.png", "g/i.png"),
        ],
    );
    assert_eq!(
        content(&result, "s.md"),
        "[[g/a]] [[b]] ![[g/i.png]] [x](g/a.md)"
    );
    assert_eq!(content(&result, "g/a.md"), "[b](b.md) [[b]]");
}

#[test]
fn rename_keeps_angle_brackets_and_crlf() {
    let result = rename(
        &[("s.md", "um\r\n[x](<a b.md>)\r\n"), ("a b.md", "")],
        &[("a b.md", "c (1).md")],
    );
    assert_eq!(content(&result, "s.md"), "um\r\n[x](<c (1).md>)\r\n");
}

#[test]
fn apply_edits_rejects_invalid_or_stale_edits() {
    let edit = |range: Range<usize>, original: &str| TextEdit {
        range,
        original: original.into(),
        replacement: "z".into(),
    };
    assert_eq!(
        apply_edits("abçd", &[edit(4..5, "d"), edit(0..1, "a")]).unwrap(),
        "zbçz"
    );
    for edits in [
        vec![edit(0..2, "ab"), edit(1..2, "b")],
        vec![edit(3..4, "")],
        vec![edit(9..10, "x")],
        vec![edit(0..1, "x")],
    ] {
        assert!(apply_edits("abçd", &edits).is_err(), "{edits:?}");
    }
}

#[test]
fn rename_keeps_the_block_fragment() {
    let source = "[[Reunião#^decisao]] ![[Reunião#^decisao]] [[Reunião#^decisao|apelido]] \
                  [x](Reunião.md#%5Edecisao)";
    let result = rename(
        &[("s.md", source), ("Reunião.md", "Texto ^decisao\n")],
        &[("Reunião.md", "Ata.md")],
    );
    assert_eq!(
        content(&result, "s.md"),
        "[[Ata#^decisao]] ![[Ata#^decisao]] [[Ata#^decisao|apelido]] [x](Ata.md#%5Edecisao)"
    );
}
