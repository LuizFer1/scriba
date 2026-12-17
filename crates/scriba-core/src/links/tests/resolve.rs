use super::*;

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
