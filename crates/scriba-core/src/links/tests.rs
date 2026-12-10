use super::*;

fn p(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

fn index(notes: &[(&str, &str)]) -> LinkIndex {
    let mut index = LinkIndex::default();
    for (path, content) in notes {
        if p(path).is_note() {
            index.update_note(&p(path), content);
        } else {
            index.add_file(&p(path));
        }
    }
    index
}

fn targets(content: &str) -> Vec<(String, Option<String>, Option<String>, bool)> {
    extract(content)
        .links
        .into_iter()
        .map(|l| (l.target, l.fragment, l.alias, l.embed))
        .collect()
}

fn s(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn tag_names(content: &str) -> Vec<String> {
    extract(content).tags.into_iter().map(|t| t.name).collect()
}

#[test]
fn extracts_every_wikilink_form_with_ranges() {
    let content = "[[Nota]] [[Nota|apelido]] [[Nota#Título]] [[Nota#^b1]] ![[img.png]] [[#Aqui]]";
    assert_eq!(
        targets(content),
        [
            ("Nota".into(), None, None, false),
            ("Nota".into(), None, s("apelido"), false),
            ("Nota".into(), s("Título"), None, false),
            ("Nota".into(), s("^b1"), None, false),
            ("img.png".into(), None, None, true),
            (String::new(), s("Aqui"), None, false),
        ]
    );
    let links = extract(content).links;
    assert_eq!(&content[links[1].range.clone()], "[[Nota|apelido]]");
    assert_eq!(&content[links[1].target_range.clone()], "Nota");
    assert_eq!(&content[links[4].range.clone()], "![[img.png]]");
}

#[test]
fn extracts_markdown_links_to_local_files_only() {
    let content = "[a](Nota.md) [b](pasta/Minha%20Nota.md#sec) [c](<Com Espaço.md>) \
        ![d](img/foto.png) [e](https://x.com/a.md) [f](#local) [g](mailto:a@b.com) [h](site) \
        [**i** `]`](x.md \"título (1)\") [![j](a.png)](b.md)";
    let links = extract(content).links;
    let found: Vec<_> = links.iter().map(|l| l.target.as_str()).collect();
    assert_eq!(
        found,
        [
            "Nota.md",
            "pasta/Minha Nota.md",
            "Com Espaço.md",
            "img/foto.png",
            "x.md",
            "b.md",
            "a.png",
        ]
    );
    assert_eq!(
        &content[links[1].target_range.clone()],
        "pasta/Minha%20Nota.md"
    );
    assert_eq!(links[1].fragment, s("sec"));
    assert_eq!(&content[links[2].target_range.clone()], "Com Espaço.md");
    assert!(links[3].embed);
    assert!(links.iter().all(|l| l.kind == LinkKind::Markdown));
}

#[test]
fn ignores_links_in_code_and_escapes() {
    let content = "`[[a]]` e ``x ` [b](b.md)``\n\n```\n[[c]] #nao\n```\n\n    [[d]]\n\n\\[[e]] [[f\ng]] [[]] [[ok]]";
    assert_eq!(targets(content), [("ok".into(), None, None, false)]);
    assert!(tag_names(content).is_empty());
}

#[test]
fn handles_table_escaped_alias_and_crlf() {
    let content = "| [[Nota\\|apelido]] |\r\n|---|\r\n| x |\r\n\r\nfim [[B]] #t\r\n";
    let data = extract(content);
    assert_eq!(data.links[0].target, "Nota");
    assert_eq!(data.links[0].alias, s("apelido"));
    assert_eq!(data.links[1].line, 5);
    assert_eq!(data.links[1].context, "fim [[B]] #t");
    assert_eq!(data.tags[0].name, "t");
}

#[test]
fn extracts_tags() {
    let content = "# Título\n## #dois\n#um texto #área/sub-item_2, (#nao) a#nao \\#nao #123 #y1984 #fim/\n\
        http://x.com/#nao `#nao` [[N #nao]] <span style=\"color: #nao\"> <!-- #nao -->";
    assert_eq!(
        tag_names(content),
        ["dois", "um", "área/sub-item_2", "y1984", "fim"]
    );
    let data = extract("a #ç b");
    assert_eq!(&"a #ç b"[data.tags[0].range.clone()], "#ç");
}

#[test]
fn reads_frontmatter_tags_and_aliases() {
    let inline = "---\ntags: [a, \"b/c\", '#d'] # comentário\naliases: [\"Um, Dois\", Três]\nrel: \"[[Outra]]\"\n---\n#corpo\n";
    let data = extract(inline);
    assert_eq!(data.frontmatter_tags, ["a", "b/c", "d"]);
    assert_eq!(data.aliases, ["Um, Dois", "Três"]);
    assert_eq!(data.links[0].target, "Outra");
    assert_eq!(data.all_tags(), ["a", "b/c", "d", "corpo"]);

    let block = "\u{feff}---\r\ntags:\r\n  - a\r\n\r\n  - \"#b\"\r\naliases:\r\n- Zé\r\nother: 1\r\n---\r\n";
    let data = extract(block);
    assert_eq!(data.frontmatter_tags, ["a", "b"]);
    assert_eq!(data.aliases, ["Zé"]);

    let scalar = "---\ntag: a, b c\nalias: Nome Longo\n---\n";
    let data = extract(scalar);
    assert_eq!(data.frontmatter_tags, ["a", "b", "c"]);
    assert_eq!(data.aliases, ["Nome Longo"]);

    let multiline = "---\ntags: [a,\n  b]\naliases:\n---\n";
    assert_eq!(extract(multiline).frontmatter_tags, ["a", "b"]);
}

#[test]
fn malformed_input_does_not_panic() {
    for content in [
        "",
        "---",
        "---\n",
        "---\ntags: [\n---\n",
        "---\ntags: \"\n---\n",
        "[[",
        "]]",
        "![[",
        "[a](",
        "#",
        "[[a|",
        "[x](%zz%2.md)",
        "[x](%ff.md)",
        "ç[[é]]ã #",
    ] {
        extract(content);
    }
}

#[test]
fn resolves_by_name_path_suffix_and_alias() {
    let index = index(&[
        ("Nota.md", ""),
        ("a/Nota.md", ""),
        ("a/b/Só.md", ""),
        ("ab/Só.md", ""),
        ("x/Outra.md", "---\naliases: [Apelido, Nota]\n---\n"),
        ("img/Foto.png", ""),
        ("Versão 1.2.md", ""),
    ]);
    let from = p("x/Outra.md");
    let resolve = |target: &str| {
        index
            .resolve(&from, target, LinkKind::Wiki)
            .map(|p| p.to_string())
    };
    assert_eq!(resolve("nota"), s("Nota.md"));
    assert_eq!(resolve("NOTA.md"), s("Nota.md"));
    assert_eq!(resolve("a/nota"), s("a/Nota.md"));
    assert_eq!(resolve("b/só"), s("a/b/Só.md"));
    assert_eq!(resolve("só"), s("ab/Só.md"));
    assert_eq!(resolve("apelido"), s("x/Outra.md"));
    assert_eq!(resolve("foto.png"), s("img/Foto.png"));
    assert_eq!(resolve("versão 1.2"), s("Versão 1.2.md"));
    assert_eq!(resolve("../a/Nota"), s("a/Nota.md"));
    assert_eq!(resolve("../../fora"), None);
    assert_eq!(resolve("nada"), None);
    assert_eq!(resolve(""), s("x/Outra.md"));
}

#[test]
fn ties_go_to_the_folder_of_the_source() {
    let index = index(&[("a/N.md", ""), ("b/N.md", ""), ("b/s.md", "")]);
    assert_eq!(
        index.resolve(&p("b/s.md"), "N", LinkKind::Wiki),
        Some(p("b/N.md"))
    );
    assert_eq!(
        index.resolve(&p("s.md"), "N", LinkKind::Wiki),
        Some(p("a/N.md"))
    );
}

#[test]
fn markdown_links_resolve_relative_to_the_source_first() {
    let index = index(&[("N.md", ""), ("a/N.md", ""), ("a/s.md", "")]);
    let resolve = |kind| index.resolve(&p("a/s.md"), "N.md", kind);
    assert_eq!(resolve(LinkKind::Markdown), Some(p("a/N.md")));
    assert_eq!(resolve(LinkKind::Wiki), Some(p("N.md")));
}

#[test]
fn answers_link_queries_and_updates_incrementally() {
    let mut index = index(&[
        ("a.md", "ver [[B]] e [[Falta]]\n[[a]] ![[f.png]]"),
        ("b.md", "volta: [[a|A]] #x/y"),
        ("c.md", "#X"),
        ("f.png", ""),
    ]);
    let outgoing: Vec<_> = index
        .outgoing(&p("a.md"))
        .into_iter()
        .map(|o| (o.link.target.clone(), o.resolved.map(|p| p.to_string())))
        .collect();
    assert_eq!(
        outgoing,
        [
            ("B".into(), s("b.md")),
            ("Falta".into(), None),
            ("a".into(), s("a.md")),
            ("f.png".into(), s("f.png")),
        ]
    );

    let backlinks = index.backlinks(&p("a.md"));
    assert_eq!(backlinks.len(), 1);
    assert_eq!(backlinks[0].source, &p("b.md"));
    assert_eq!(backlinks[0].link.context, "volta: [[a|A]] #x/y");

    let unresolved = index.unresolved();
    assert_eq!(unresolved.len(), 1);
    assert_eq!(unresolved[0].link.target, "Falta");

    assert_eq!(
        index.tags(),
        [
            TagCount {
                name: "x".into(),
                count: 2
            },
            TagCount {
                name: "x/y".into(),
                count: 1
            },
        ]
    );
    assert_eq!(index.notes_with_tag("#x"), [p("b.md"), p("c.md")]);
    assert_eq!(index.notes_with_tag("X/Y"), [p("b.md")]);

    index.update_note(&p("falta.md"), "");
    assert!(index.unresolved().is_empty());
    index.update_note(&p("b.md"), "nada");
    assert!(index.backlinks(&p("a.md")).is_empty());
    index.remove(&p("falta.md"));
    assert_eq!(index.unresolved().len(), 1);
}

#[test]
fn aliases_follow_updates_and_removals() {
    let mut index = index(&[("a.md", "---\naliases: [um]\n---\n")]);
    let resolve = |index: &LinkIndex, target| index.resolve(&p("z.md"), target, LinkKind::Wiki);
    assert_eq!(resolve(&index, "um"), Some(p("a.md")));
    index.update_note(&p("a.md"), "---\naliases: [dois]\n---\n");
    assert_eq!(resolve(&index, "um"), None);
    index.rename(&p("a.md"), &p("b.md"));
    assert_eq!(resolve(&index, "dois"), Some(p("b.md")));
    assert_eq!(resolve(&index, "a"), None);
    index.remove(&p("b.md"));
    assert_eq!(resolve(&index, "dois"), None);
}

#[test]
fn builds_the_graph() {
    let index = index(&[
        ("a.md", "[[b]] [[b#x]] [[a]] [[Falta]] ![[f.png]]"),
        ("b.md", "[[a]] [[falta]]"),
        ("f.png", ""),
        ("solto.png", ""),
    ]);
    let graph = index.graph();
    let nodes: Vec<_> = graph
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.kind))
        .collect();
    assert_eq!(
        nodes,
        [
            ("a.md", NodeKind::Note),
            ("b.md", NodeKind::Note),
            ("Falta", NodeKind::Unresolved),
            ("f.png", NodeKind::File),
        ]
    );
    assert_eq!(graph.edges, [(0, 1), (0, 2), (0, 3), (1, 0), (1, 2)]);
}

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

/// Gerador pseudoaleatório com semente, para um caso que falha poder ser
/// repetido.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// Poucos nomes, repetidos em pastas diferentes: só com colisões um nome novo
/// muda o destino de um link que já existia.
const FOLDERS: [&str; 4] = ["", "a/", "b/", "a/n/"];
const STEMS: [&str; 6] = ["n", "M", "x y", "k", "Σς", "a"];
const ATTACHMENTS: [&str; 3] = ["f.png", "n.pdf", "n"];
const LINKS: [&str; 27] = [
    "[[n]]",
    "[[N]]",
    "[[m]]",
    "[[a/n]]",
    "[[n/n]]",
    "[[/b/n]]",
    "[[./n]]",
    "[[../n]]",
    "[[a/../m]]",
    "[[n.md]]",
    "[[k]]",
    "[[um]]",
    "[[Dois|d]]",
    "[[x y#t]]",
    "[x](x%20y.md)",
    "[n](n.md)",
    "[n](../a/n.md)",
    "[n](n/m.md)",
    "[[./a/]]",
    "[[../a/]]",
    "[[b/.]]",
    "[[..]]",
    "[[#aqui]]",
    "![[f.png]]",
    "[[n.pdf]]",
    "[[σς]]",
    "[[.\\m]]",
];
const ALIASES: [&str; 5] = ["um", "dois", "n", "a/n", "M"];

fn random_note(random: &mut Random) -> String {
    let mut text = String::new();
    if random.below(3) == 0 {
        let first = random.pick(&ALIASES);
        let second = random.pick(&ALIASES);
        text = format!("---\naliases: [{first}, {second}]\n---\n");
    }
    for _ in 0..random.below(5) {
        text.push_str(random.pick(&LINKS));
        text.push('\n');
    }
    text
}

fn random_note_path(random: &mut Random) -> VaultPath {
    let folder = random.pick(&FOLDERS);
    p(&format!("{folder}{}.md", random.pick(&STEMS)))
}

/// O vault: o texto de cada nota; `None` para um anexo.
type Model = BTreeMap<VaultPath, Option<String>>;

fn rebuild(model: &Model) -> LinkIndex {
    let mut index = LinkIndex::default();
    for (path, content) in model {
        match content {
            Some(content) => index.update_note(path, content),
            None => index.add_file(path),
        }
    }
    index
}

/// As consultas como eram antes do índice reverso: resolvendo tudo na hora.
fn scan_links(index: &LinkIndex) -> impl Iterator<Item = (&VaultPath, &Link, Option<VaultPath>)> {
    index.notes.iter().flat_map(move |(source, entry)| {
        entry.data.links.iter().map(move |link| {
            let found = index.names.resolve(source, &link.target, link.kind);
            (source, link, found)
        })
    })
}

fn pairs<'a>(links: &[LinkRef<'a>]) -> Vec<(&'a VaultPath, &'a Link)> {
    links.iter().map(|r| (r.source, r.link)).collect()
}

fn check(index: &LinkIndex, model: &Model, random: &mut Random, context: &str) {
    let fresh = rebuild(model);
    assert!(index.notes == fresh.notes, "notas e destinos: {context}");
    assert!(index.reverse == fresh.reverse, "índice reverso: {context}");

    for (source, entry) in &index.notes {
        let resolved: Vec<_> = entry
            .data
            .links
            .iter()
            .map(|link| index.names.resolve(source, &link.target, link.kind))
            .collect();
        assert_eq!(entry.targets, resolved, "{source}: {context}");
    }
    for path in model.keys() {
        let expected: Vec<_> = scan_links(index)
            .filter(|(source, _, found)| *source != path && found.as_ref() == Some(path))
            .map(|(source, link, _)| (source, link))
            .collect();
        assert_eq!(
            pairs(&index.backlinks(path)),
            expected,
            "backlinks de {path}: {context}"
        );
    }
    let expected: Vec<_> = scan_links(index)
        .filter(|(.., found)| found.is_none())
        .map(|(source, link, _)| (source, link))
        .collect();
    assert_eq!(pairs(&index.unresolved()), expected, "{context}");
    assert_eq!(index.graph(), fresh.graph(), "{context}");

    // Uma movimentação qualquer: as notas candidatas têm de bastar.
    let paths: Vec<_> = model.keys().cloned().collect();
    if paths.is_empty() {
        return;
    }
    let old = paths[random.below(paths.len())].clone();
    let new = if old.is_note() {
        random_note_path(random)
    } else {
        p(&format!("{}{}", random.pick(&FOLDERS), old.name()))
    };
    if model.contains_key(&new) {
        return;
    }
    let moves = vec![(old, new)];
    let moved = moves.iter().map(|(a, b)| (a, b)).collect();
    let names = rename::names_after(&index.names, &index.notes, &moves);
    let expected: Vec<_> = index
        .notes
        .iter()
        .filter_map(|(source, entry)| rename::edits_for(source, entry, &moved, &names))
        .collect();
    assert_eq!(
        index.rename_edits(&moves),
        expected,
        "renomear {moves:?}: {context}"
    );
}

/// Atualizar, remover, renomear e anexar em ordem qualquer tem de dar o mesmo
/// índice que montar tudo de novo.
#[test]
fn incremental_updates_equal_a_rebuild() {
    for seed in 1..=120u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut index = LinkIndex::default();
        let mut model = Model::new();
        for step in 0..40 {
            let existing: Vec<_> = model.keys().cloned().collect();
            let any =
                (!existing.is_empty()).then(|| existing[random.below(existing.len())].clone());
            let operation = random.below(10);
            match (operation, any) {
                (0..=3, _) => {
                    let path = random_note_path(&mut random);
                    let content = random_note(&mut random);
                    index.update_note(&path, &content);
                    model.insert(path, Some(content));
                }
                (4, _) => {
                    let folder = random.pick(&FOLDERS);
                    let path = p(&format!("{folder}{}", random.pick(&ATTACHMENTS)));
                    index.add_file(&path);
                    model.entry(path).or_insert(None);
                }
                (5, Some(path)) => {
                    index.remove(&path);
                    model.remove(&path);
                }
                (6, Some(old)) => {
                    // Uma nota que deixa de ser UTF-8 vira só um nome.
                    index.remove(&old);
                    index.add_file(&old);
                    model.insert(old, None);
                }
                (7, Some(old)) => {
                    let new = if old.is_note() {
                        random_note_path(&mut random)
                    } else {
                        p(&format!("{}{}", random.pick(&FOLDERS), old.name()))
                    };
                    // Trocar só as maiúsculas também é renomear.
                    if !model.contains_key(&new) {
                        index.rename(&old, &new);
                        let content = model.remove(&old).unwrap();
                        model.insert(new, content);
                    }
                }
                (8, Some(_)) => {
                    // Uma pasta inteira, de uma vez.
                    let moves: Vec<_> = existing
                        .iter()
                        .filter_map(|old| {
                            let rest = old.as_str().strip_prefix("a/")?;
                            Some((old.clone(), p(&format!("c/{rest}"))))
                        })
                        .filter(|(_, new)| !model.contains_key(new))
                        .collect();
                    index.rename_all(moves.iter().map(|(a, b)| (a, b)));
                    for (old, new) in moves {
                        let content = model.remove(&old).unwrap();
                        model.insert(new, content);
                    }
                }
                (_, _) => {
                    // Carga em lote por cima do que já existe.
                    let batch: Vec<_> = (0..3)
                        .map(|_| (random_note_path(&mut random), random_note(&mut random)))
                        .collect::<BTreeMap<_, _>>()
                        .into_iter()
                        .collect();
                    let notes = batch
                        .iter()
                        .map(|(path, text)| (path.clone(), extract(text)));
                    // Na mesma leva, um arquivo some e outro vira só um nome.
                    let batched: BTreeSet<_> = batch.iter().map(|(path, _)| path).collect();
                    let mut others = existing.iter().filter(|path| !batched.contains(path));
                    let (gone, binary) = (others.next(), others.next());
                    index.update_all(gone, notes, binary);
                    if let Some(gone) = gone {
                        model.remove(gone);
                    }
                    if let Some(binary) = binary {
                        model.insert(binary.clone(), None);
                    }
                    model.extend(batch.into_iter().map(|(path, text)| (path, Some(text))));
                }
            }
            let context = format!("semente {seed}, passo {step}, operação {operation}");
            check(&index, &model, &mut random, &context);
        }
    }
}

#[test]
fn reads_the_values_of_the_other_properties() {
    let data = extract(
        "---\ntags: [x]\nProjetos: [Connectsys, \"Portal, novo\"]\nTasks:\n  - 3767\n  - '4012'\n\
         cliente: Rua X, 10 # nota\nrel: \"[[Outra]]\"\nsolto: [[Outra]]\nobj:\n  dentro: não\n\
         texto: |\n  Connectsys\naberta: [a\nalias: Apelido\n---\n",
    );
    assert_eq!(
        data.properties,
        [
            "Connectsys",
            "Portal, novo",
            "3767",
            "4012",
            "Rua X, 10",
            "a",
        ]
    );
    // A lista sem fechar não engole as chaves seguintes.
    assert_eq!(data.aliases, ["Apelido"]);
    assert_eq!(data.frontmatter_tags, ["x"]);
}

#[test]
fn property_values_link_notes_only_in_the_graph() {
    let path = |p: &str| VaultPath::new(p).unwrap();
    let mut index = LinkIndex::default();
    index.update_note(
        &path("dia.md"),
        "---\nProjetos: [connectsys, Nada, dia, foto.png]\nTasks: [3767]\n---\n",
    );
    index.update_note(&path("Projetos/Connectsys.md"), "");
    index.update_note(&path("Tasks/3767.md"), "");
    index.add_file(&path("foto.png"));

    let links: Vec<(String, String)> = index
        .property_links()
        .map(|(from, to)| (from.to_string(), to.to_string()))
        .collect();
    assert_eq!(
        links,
        [
            ("dia.md".to_owned(), "Projetos/Connectsys.md".to_owned()),
            ("dia.md".to_owned(), "Tasks/3767.md".to_owned()),
        ]
    );
    // Não são links: nada de backlinks, inexistentes ou edições ao renomear.
    assert!(index.backlinks(&path("Tasks/3767.md")).is_empty());
    assert!(index.unresolved().is_empty());
    assert!(index.graph().edges.is_empty());
    let moves = [(path("Tasks/3767.md"), path("Tasks/9999.md"))];
    assert!(index.rename_edits(&moves).is_empty());
}
