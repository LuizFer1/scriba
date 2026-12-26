use scriba_core::links::LinkIndex;
use scriba_core::vault::{ExcludedFolders, VaultPath};
use scriba_features::tasks::parse_note;

use super::*;

fn path(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

fn vault() -> LinkIndex {
    let mut links = LinkIndex::default();
    for (name, content) in [
        ("a.md", "#projeto [[b]] [[sumida]] ![[foto.png]]"),
        ("pasta/b.md", "[[a]] [[c]]"),
        ("c.md", "[[d]]"),
        ("d.md", ""),
        ("solta.md", "#outra"),
    ] {
        links.update_note(&path(name), content);
    }
    links.add_file(&path("foto.png"));
    links
}

fn labels(data: &GraphData) -> Vec<&str> {
    let mut labels: Vec<&str> = data.nodes.iter().map(|node| node.label.as_str()).collect();
    labels.sort_unstable();
    labels
}

#[test]
fn notes_and_ghosts_without_attachments() {
    let all = notes_graph(
        &vault(),
        &Filter {
            ghosts: true,
            ..Filter::default()
        },
        None,
    );
    assert_eq!(labels(&all), ["a", "b", "c", "d", "solta", "sumida"]);
    // a<->b é uma aresta só.
    assert_eq!(all.edges.len(), 4);
    let plain = notes_graph(&vault(), &Filter::default(), None);
    assert_eq!(labels(&plain), ["a", "b", "c", "d", "solta"]);
    assert_eq!(plain.edges.len(), 3);
}

#[test]
fn filters_by_text_tag_and_folder() {
    let links = vault();
    let only = |filter: Filter| {
        let data = notes_graph(&links, &filter, None);
        labels(&data)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let filter = |text: &str, tag: &str, folder: &str| Filter {
        text: text.into(),
        tag: tag.into(),
        folder: folder.into(),
        ghosts: true,
        done: true,
        ..Filter::default()
    };
    assert_eq!(only(filter("SOL", "", "")), ["solta"]);
    assert_eq!(only(filter("", "#proj", "")), ["a", "sumida"]);
    assert_eq!(only(filter("", "", "pasta/")), ["b"]);
    assert!(only(filter("", "naotem", "")).is_empty());
}

#[test]
fn local_graph_goes_n_hops_from_the_center() {
    let links = vault();
    let center = path("a.md");
    let hops = |n| {
        let data = notes_graph(&links, &Filter::default(), Some((&center, n)));
        labels(&data).join(",")
    };
    assert_eq!(hops(0), "a");
    assert_eq!(hops(1), "a,b");
    assert_eq!(hops(2), "a,b,c");
    assert_eq!(hops(3), "a,b,c,d");
    // O centro fica mesmo que o filtro não o aceite.
    let filter = Filter {
        text: "c".into(),
        ..Filter::default()
    };
    // `b` não passa no filtro, mas liga o centro a `c`.
    let data = notes_graph(&links, &filter, Some((&center, 2)));
    assert_eq!(labels(&data), ["a", "b", "c"]);
}

#[test]
fn the_search_matches_names_and_aliases_not_paths() {
    let mut links = vault();
    links.update_note(&path("pasta/e.md"), "---\naliases: [Apelido]\n---\n");
    let search = |text: &str| {
        let filter = Filter {
            text: text.into(),
            ..Filter::default()
        };
        let data = notes_graph(&links, &filter, None);
        labels(&data).join(",")
    };
    assert_eq!(search("md"), "");
    assert_eq!(search("pasta"), "");
    assert_eq!(search("apeli"), "e");
}

#[test]
fn task_graph_has_both_edge_kinds_state_and_groups() {
    let mut tasks = parse_note(
        Path::new("p/a.md"),
        "- [ ] pai #casa\n  - [x] filho\n- [ ] espera [dependsOn:: z]\n",
    );
    tasks.extend(parse_note(
        Path::new("b.md"),
        "- [ ] base [id:: z]\n- [ ] x [id:: x] [dependsOn:: y]\n- [ ] y [id:: y] [dependsOn:: x]\n",
    ));
    let all = task_graph(
        &tasks,
        &Filter {
            done: true,
            ..Filter::default()
        },
    );
    assert_eq!(all.nodes.len(), 6);
    let node = |label: &str| {
        all.nodes
            .iter()
            .position(|node| node.label.starts_with(label))
            .unwrap() as u32
    };
    let edge = |from, to| {
        all.edges
            .iter()
            .find(|edge| edge.from == node(from) && edge.to == node(to))
            .copied()
            .unwrap()
    };
    assert_eq!(edge("pai", "filho").style, EdgeStyle::Subtask);
    assert_eq!(edge("espera", "base").style, EdgeStyle::Depends);
    assert!(edge("x", "y").cycle && edge("y", "x").cycle);
    assert!(!edge("espera", "base").cycle);
    let kind = |label| all.nodes[node(label) as usize].kind;
    assert_eq!(
        kind("espera"),
        NodeKind::Task {
            done: false,
            blocked: true,
            cycle: false
        }
    );
    assert!(matches!(kind("filho"), NodeKind::Task { done: true, .. }));
    assert_ne!(
        all.nodes[node("pai") as usize].group,
        all.nodes[node("base") as usize].group
    );
    assert_eq!(all.nodes[node("base") as usize].key, "#z");

    let open = task_graph(&tasks, &Filter::default());
    assert_eq!(open.nodes.len(), 5);
    let tagged = task_graph(
        &tasks,
        &Filter {
            tag: "casa".into(),
            ..Filter::default()
        },
    );
    assert_eq!(tagged.nodes.len(), 1);
    assert!(tagged.edges.is_empty());
}

#[test]
fn camera_zoom_keeps_the_point_under_the_cursor() {
    let size = [800., 600.];
    let mut camera = Camera::default();
    camera.pan([50., -20.]);
    let before = camera.to_world([100., 200.], size);
    camera.zoom_at(2.5, [100., 200.], size);
    let after = camera.to_world([100., 200.], size);
    assert!((before[0] - after[0]).abs() < 1e-3 && (before[1] - after[1]).abs() < 1e-3);
    camera.zoom_at(1e9, [0., 0.], size);
    assert_eq!(camera.zoom, MAX_ZOOM);

    let fit = Camera::fit(&[[-1000., 0.], [1000., 100.]], size);
    let left = fit.to_screen([-1000., 0.], size);
    let right = fit.to_screen([1000., 100.], size);
    assert!(left[0] >= 0. && right[0] <= 800. && fit.center == [0., 50.]);
    assert_eq!(Camera::fit(&[], size), Camera::default());
}

#[test]
fn properties_and_tags_connect_notes_that_have_no_links() {
    let mut links = LinkIndex::default();
    for (name, content) in [
        (
            "dia.md",
            "---\ntags: [Relatorio]\nProjetos: [Connectsys]\n---\n",
        ),
        ("outro.md", "---\ntags: [relatorio]\n---\n#extra"),
        ("Connectsys.md", ""),
    ] {
        links.update_note(&path(name), content);
    }
    let shown = |tags: bool, properties: bool, text: &str| {
        let filter = Filter {
            tags,
            properties,
            text: text.to_owned(),
            ..Filter::default()
        };
        let data = notes_graph(&links, &filter, None);
        let labels: Vec<String> = data.nodes.iter().map(|n| n.label.clone()).collect();
        (labels.join(" "), data.edges.len())
    };
    assert_eq!(
        shown(false, false, ""),
        ("Connectsys dia outro".to_owned(), 0)
    );
    assert_eq!(
        shown(false, true, ""),
        ("Connectsys dia outro".to_owned(), 1)
    );
    assert_eq!(
        shown(true, true, ""),
        ("Connectsys dia outro #Relatorio #extra".to_owned(), 4)
    );
    // Com um filtro, só as tags das notas mostradas.
    assert_eq!(shown(true, true, "dia"), ("dia #Relatorio".to_owned(), 1));

    // No grafo local, as propriedades e as tags contam como ligações.
    let filter = Filter {
        tags: true,
        properties: true,
        ..Filter::default()
    };
    let local = notes_graph(&links, &filter, Some((&path("Connectsys.md"), 2)));
    let labels: Vec<&str> = local.nodes.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(labels, ["Connectsys", "dia", "#Relatorio"]);
}

#[test]
fn a_layout_saved_by_an_older_version_keeps_only_pinned_points() {
    let old = r#"{"nodes":{"a":{"x":1.0,"y":2.0},"b":{"x":3.0,"y":4.0,"pinned":true}}}"#;
    let positions = Positions::parse(old);
    assert_eq!(positions.nodes.keys().collect::<Vec<_>>(), ["b"]);
    assert_eq!(Positions::parse(&positions.to_json()), positions);
}

#[test]
fn notes_are_grouped_by_first_folder_or_first_tag() {
    let mut links = LinkIndex::default();
    for (name, content) in [
        ("Projetos/a/x.md", "---\ntags: [Casa, outra]\n---\n"),
        ("Projetos/y.md", "#obra"),
        ("solta.md", ""),
        ("sozinha.md", ""),
    ] {
        links.update_note(&path(name), content);
    }
    let grouped = |color_by| {
        let filter = Filter {
            color_by,
            tags: true,
            ..Filter::default()
        };
        let data = notes_graph(&links, &filter, None);
        let names: Vec<(String, Option<String>)> = data
            .nodes
            .iter()
            .map(|node| {
                let group = data.groups.get(node.group as usize).cloned();
                (node.label.clone(), group)
            })
            .collect();
        let mut ids: Vec<u32> = data.nodes.iter().map(|node| node.group).collect();
        ids.sort_unstable();
        ids.dedup();
        (data.groups, names, ids.len())
    };
    let own = |names: &[(String, Option<String>)], label: &str| {
        names.iter().find(|(l, _)| l == label).unwrap().1.clone()
    };

    let (groups, names, ids) = grouped(ColorBy::Folder);
    assert_eq!(groups, ["Projetos"]);
    assert_eq!(own(&names, "y"), Some("Projetos".into()));
    assert_eq!(own(&names, "x"), Some("Projetos".into()));
    assert_eq!(own(&names, "solta"), None);
    // `Projetos` e um grupo para cada um dos outros nós.
    assert_eq!(ids, names.len() - 1);

    let (groups, names, _) = grouped(ColorBy::Tag);
    assert_eq!(groups, ["Casa", "obra"]);
    assert_eq!(own(&names, "x"), Some("Casa".into()));
    assert_eq!(own(&names, "#Casa"), Some("Casa".into()));
    assert_eq!(own(&names, "#outra"), None);
    assert!(grouped(ColorBy::None).0.is_empty());
}

#[test]
fn more_labels_appear_as_the_graph_gets_closer() {
    let budgets: Vec<usize> = [0., 0.1, 0.4, 0.79, 0.8, 2.]
        .into_iter()
        .map(label_budget)
        .collect();
    assert_eq!(budgets, [4, 8, 22, 39, 250, 250]);
}

#[test]
fn a_group_color_depends_only_on_its_name() {
    // O valor fixo garante que a cor não muda de uma versão para outra.
    assert_eq!(stable_slot("Projetos", 9), stable_slot("projetos", 9));
    let slots: Vec<usize> = ["Projetos", "Tasks", "Relatorios", "Repositorios"]
        .iter()
        .map(|name| stable_slot(name, 9))
        .collect();
    assert!(slots.iter().any(|slot| *slot != slots[0]));
}

#[test]
fn a_colliding_label_tries_its_other_places_and_then_yields() {
    let only = |b: [f32; 4]| [b; 4];
    let labels = [
        only([0., 0., 50., 14.]),
        // Cobre o primeiro: some.
        only([40., 5., 50., 14.]),
        // Só cobria o que sumiu: aparece.
        only([60., 5., 50., 14.]),
        // Encostado não é sobreposto.
        only([0., 14., 50., 14.]),
        // A primeira posição está ocupada; a segunda, livre.
        [[10., 2., 20., 14.], [10., -14., 20., 14.], [0.; 4], [0.; 4]],
        // Cobre o disco de um nó: vai para o lado.
        [
            [200., 0., 20., 14.],
            [200., 0., 20., 14.],
            [240., 0., 20., 14.],
            [0.; 4],
        ],
    ];
    let disc = [[205., 5., 6., 6.]];
    assert_eq!(
        place_labels(&labels, &disc, 0),
        [Some(0), None, Some(0), Some(0), Some(1), Some(2)]
    );
    // O que tem prioridade aparece mesmo sem lugar.
    assert_eq!(
        place_labels(&[only([0., 0., 50., 14.])], &[[10., 0., 5., 5.]], 1),
        [Some(0)]
    );
    assert!(place_labels(&[], &[], 0).is_empty());
}

#[test]
fn positions_round_trip_and_garbage_is_empty() {
    let mut positions = Positions::default();
    positions.nodes.insert(
        "ação.md".into(),
        Saved {
            x: 1.5,
            y: -2.,
            pinned: false,
        },
    );
    positions.nodes.insert(
        "b.md".into(),
        Saved {
            x: 0.,
            y: 0.,
            pinned: true,
        },
    );
    assert_eq!(Positions::parse(&positions.to_json()), positions);
    assert_eq!(Positions::parse("{{{"), Positions::default());
}

#[test]
fn excluded_notes_leave_the_graph() {
    let filter = Filter {
        excluded: ExcludedFolders::new(&["pasta".to_owned()]),
        ..Filter::default()
    };
    let data = notes_graph(&vault(), &filter, None);
    assert_eq!(labels(&data), ["a", "c", "d", "solta"]);
    assert_eq!(data.edges.len(), 1);
    // Um destino inexistente citado só por nota excluída não aparece.
    let mut links = vault();
    links.update_note(&path("pasta/e.md"), "[[fantasma]]");
    let filter = Filter {
        ghosts: true,
        ..filter
    };
    let data = notes_graph(&links, &filter, None);
    assert!(labels(&data).contains(&"sumida"));
    assert!(!labels(&data).contains(&"fantasma"));
}

#[test]
fn an_excluded_task_still_blocks_in_the_task_graph() {
    let mut tasks = parse_note(Path::new("casa.md"), "- [ ] A [dependsOn:: x1]\n");
    tasks.extend(parse_note(Path::new("privado/b.md"), "- [ ] X [id:: x1]\n"));
    let filter = Filter {
        excluded: ExcludedFolders::new(&["privado".to_owned()]),
        ..Filter::default()
    };
    let data = task_graph(&tasks, &filter);
    assert_eq!(data.nodes.len(), 1);
    assert_eq!(data.groups, vec!["casa.md".to_owned()]);
    assert_eq!(
        data.nodes[0].kind,
        NodeKind::Task {
            done: false,
            blocked: true,
            cycle: false
        }
    );
}

#[test]
fn task_cards_start_in_columns_without_overlapping() {
    let tasks = parse_note(
        Path::new("a.md"),
        "- [ ] escrever [id:: e]\n- [ ] revisar [id:: r] [dependsOn:: e]\n- [ ] site\n  - [ ] página\n- [ ] ovo [id:: o] [dependsOn:: g]\n- [ ] galinha [id:: g] [dependsOn:: o]\n- [ ] solta\n",
    );
    let data = task_graph(
        &tasks,
        &Filter {
            done: true,
            ..Filter::default()
        },
    );
    let spots = layered(&data);
    let at = |label: &str| {
        let node = data
            .nodes
            .iter()
            .position(|node| node.label == label)
            .unwrap();
        spots[node]
    };
    // O que vem antes à esquerda, na mesma linha; a subtarefa à direita e abaixo.
    assert!(at("escrever")[0] < at("revisar")[0]);
    assert_eq!(at("escrever")[1], at("revisar")[1]);
    assert!(at("site")[0] < at("página")[0] && at("site")[1] < at("página")[1]);
    // Os dois do ciclo, lado a lado; o solto, embaixo de todos.
    assert_eq!(at("ovo")[1], at("galinha")[1]);
    assert_ne!(at("ovo")[0], at("galinha")[0]);
    assert!(spots.iter().all(|spot| spot[1] <= at("solta")[1]));
    for (i, a) in spots.iter().enumerate() {
        for b in &spots[i + 1..] {
            let apart = (0..2).any(|axis| (a[axis] - b[axis]).abs() >= 2. * HALF_CARD[axis]);
            assert!(apart, "{a:?} cobre {b:?}");
        }
    }
}
