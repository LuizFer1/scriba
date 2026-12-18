use super::*;
use scriba_app::views::graph::{LinkPreview, Mode as GraphMode};
use scriba_app::views::graph_model::EdgeStyle;

const LINKED: &[(&str, &str)] = &[
    ("Casa.md", "# Casa\n\n[[Obra]] e [[Sumida]] #lar\n"),
    ("projetos/Obra.md", "[[Orçamento]]\n"),
    ("projetos/Orçamento.md", "valores\n"),
    ("Solta.md", "sem ligações\n"),
];

#[gpui_kit::test]
fn the_notes_graph_filters_goes_local_and_opens_a_note(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        let path = VaultPath::new("projetos/Obra.md").unwrap();
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(h.cx);
    let graph = h.graph();
    assert_eq!(h.nodes(), ["Casa", "Obra", "Orçamento", "Solta", "Sumida"]);
    assert!(h.cx.read(|cx| graph.read(cx).is_idle()));
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 3);

    h.click("graph-ghosts");
    assert_eq!(h.nodes(), ["Casa", "Obra", "Orçamento", "Solta"]);

    // Um salto em volta da nota que estava aberta.
    h.click("graph-local");
    assert_eq!(h.nodes(), ["Casa", "Obra", "Orçamento"]);
    h.cx.update(|_, cx| graph.update(cx, |graph, cx| graph.set_local(false, 1, cx)));
    settle(h.cx);
    assert_eq!(h.nodes().len(), 4);

    let at = h.node("Solta");
    h.cx.simulate_click(at, Modifiers::none());
    settle(h.cx);
    let open = h.cx.read(|cx| shell.read(cx).active_path());
    assert_eq!(open.unwrap().as_str(), "Solta.md");
}

#[gpui_kit::test]
fn zoom_pan_and_dragged_nodes_stay_and_are_remembered(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let before = h.cx.read(|cx| graph.read(cx).camera());
    h.keys("+");
    let zoomed = h.cx.read(|cx| graph.read(cx).camera());
    assert!(zoomed.zoom > before.zoom);
    h.keys("left");
    assert!(h.cx.read(|cx| graph.read(cx).camera()).center[0] < zoomed.center[0]);
    h.keys("0");
    assert_eq!(h.cx.read(|cx| graph.read(cx).camera()), before);

    let from = h.node("Solta");
    let to = from + point(px(60.), px(40.));
    h.drag(from, to);
    let at = h.node("Solta");
    assert!(
        (at.x - to.x).abs() < px(1.) && (at.y - to.y).abs() < px(1.),
        "{at:?} {to:?}"
    );
    // O arrasto move sem prender, e o lugar é guardado.
    let saved = h.read(".scriba/graph/notes.json");
    assert!(saved.contains(r#""Solta.md":{"#) && !saved.contains("pinned"));
    // As notas não mudam por causa do grafo.
    assert_eq!(h.read("Solta.md"), "sem ligações\n");

    // Prender e soltar é pelo menu do botão direito.
    let pinned = |h: &mut Harness| h.read(".scriba/graph/notes.json").contains("pinned");
    let at = h.node("Solta");
    h.menu(at, 1);
    assert!(pinned(&mut h));
    // Depois do menu, os atalhos do grafo continuam valendo.
    h.keys("u");
    assert!(!pinned(&mut h));
    let at = h.node("Solta");
    h.menu(at, 1);
    assert!(pinned(&mut h));
    let at = h.node("Solta");
    h.menu(at, 1);
    assert!(!pinned(&mut h));

    h.keys("u");
    assert!(!h.read(".scriba/graph/notes.json").contains("pinned"));
}

const FILTER_FIELDS: [&str; 3] = [
    "graph-field-search",
    "graph-field-tag",
    "graph-field-folder",
];

#[gpui_kit::test]
fn the_graph_filters_take_every_character_the_shortcuts_use(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    for (index, selector) in FILTER_FIELDS.into_iter().enumerate() {
        let field =
            h.cx.read(|cx| graph.read(cx).filter_fields()[index].clone());
        let state = |h: &mut Harness| {
            h.cx.read(|cx| {
                let field = field.read(cx);
                (field.value().to_string(), field.cursor())
            })
        };
        h.click(selector);
        h.type_text("lunt0+=-");
        assert_eq!(state(&mut h), ("lunt0+=-".to_owned(), 8), "{selector}");

        let camera = h.cx.read(|cx| graph.read(cx).camera());
        h.keys("left left");
        assert_eq!(state(&mut h).1, 6, "{selector}");
        h.keys("right");
        assert_eq!(state(&mut h).1, 7, "{selector}");
        h.keys("up down");
        h.cx.read(|cx| {
            let graph = graph.read(cx);
            assert_eq!(graph.camera(), camera, "{selector}");
            assert_eq!(graph.mode(), GraphMode::Notes);
            assert!(!graph.local());
        });
        h.keys("ctrl-a backspace");
        assert_eq!(state(&mut h).0, "", "{selector}");

        // Escape devolve o foco ao grafo: a mesma tecla volta a ser atalho.
        h.keys("escape t");
        assert_eq!(h.cx.read(|cx| graph.read(cx).mode()), GraphMode::Tasks);
        assert_eq!(state(&mut h).0, "", "{selector}");
        h.keys("n");
    }
}

#[gpui_kit::test]
fn the_graph_shortcuts_work_while_the_graph_has_focus(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        let path = VaultPath::new("projetos/Obra.md").unwrap();
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(h.cx);
    // Logo ao abrir, sem clique nenhum.
    let graph = h.graph();
    let local = |h: &mut Harness| h.cx.read(|cx| graph.read(cx).local());
    h.keys("l");
    assert!(local(&mut h));
    h.keys("l");
    assert!(!local(&mut h));

    // Um clique num botão ou numa parte vazia da barra ou do rodapé.
    h.click("graph-ghosts");
    h.keys("l");
    assert!(local(&mut h), "depois de um botão");
    let area = h.bounds("graph-area");
    for at in [
        point(area.right() - px(8.), area.top() - px(8.)),
        point(area.right() - px(8.), area.bottom() + px(8.)),
    ] {
        h.click("graph-field-search");
        h.cx.simulate_click(at, Modifiers::none());
        settle(h.cx);
        let was = local(&mut h);
        h.keys("l");
        assert_ne!(local(&mut h), was, "depois de um clique em {at:?}");
    }

    // Saindo de um campo com Tab, o Escape também volta ao grafo.
    h.click("graph-field-folder");
    h.keys("tab escape");
    let was = local(&mut h);
    h.keys("l");
    assert_ne!(local(&mut h), was, "depois de Tab e Escape");

    // De volta de outra aba.
    h.view(TASKS_VIEW);
    h.view(GRAPH_VIEW);
    h.keys("t");
    assert_eq!(h.cx.read(|cx| graph.read(cx).mode()), GraphMode::Tasks);
    h.keys("n");
    assert_eq!(h.cx.read(|cx| graph.read(cx).mode()), GraphMode::Notes);
}

fn graph_file(h: &Harness, name: &str) -> String {
    std::fs::read_to_string(h.vault.path().join(".scriba/graph").join(name)).unwrap_or_default()
}

#[gpui_kit::test]
fn a_layout_cut_short_is_not_written_to_disk(cx: &mut TestAppContext) {
    let h = open(cx, LINKED);
    let shell = h.shell.clone();
    // Um quadro desenhado, sem deixar o layout rodar.
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_view(GRAPH_VIEW, window, cx));
    });
    h.cx.update(|window, cx| window.draw(cx).clear(cx));
    let graph = h.graph.borrow().clone().unwrap();
    h.cx.update(|_, cx| graph.update(cx, |graph, cx| graph.set_mode(GraphMode::Tasks, cx)));
    settle(h.cx);
    let saved = graph_file(&h, "notes.json");
    assert!(!saved.contains("Solta.md"), "{saved}");
}

#[gpui_kit::test]
fn a_new_id_does_not_move_or_unpin_the_target(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] pintar\n"), ("b.md", "- [ ] lixar\n")]);
    let graph = h.graph();
    h.click("graph-tasks");
    let area = h.bounds("graph-area");
    let aside = point(area.left() + px(90.), area.top() + px(90.));
    let from = h.node("lixar");
    h.drag(from, aside);
    let at = h.node("lixar");
    h.menu(at, 1);
    let target = |h: &mut Harness| {
        h.cx.read(|cx| {
            let graph = graph.read(cx);
            let nodes = &graph.data().nodes;
            let at = nodes.iter().position(|node| node.label == "lixar").unwrap();
            (graph.is_pinned(at), graph.positions()[at])
        })
    };
    let before = target(&mut h);
    assert!(before.0);
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.shift_drag(from, to);
    assert!(h.read("b.md").contains("[id:: "));
    assert_eq!(target(&mut h), before);
}

#[gpui_kit::test]
fn changing_tabs_does_not_rebuild_the_graph(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let builds = h.cx.read(|cx| graph.read(cx).builds());
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        let path = VaultPath::new("Casa.md").unwrap();
        shell.update(cx, |shell, cx| shell.open_note(&path, true, window, cx));
    });
    settle(h.cx);
    h.view(GRAPH_VIEW);
    assert_eq!(h.cx.read(|cx| graph.read(cx).builds()), builds);
}

#[gpui_kit::test]
fn positions_of_notes_that_are_gone_are_dropped(cx: &mut TestAppContext) {
    let stale =
        r#"{"version":2,"nodes":{"Sumiu.md":{"x":1.0,"y":2.0},"?velho":{"x":3.0,"y":4.0}}}"#;
    let mut h = open(cx, LINKED);
    write_notes(h.vault.path(), &[(".scriba/graph/notes.json", stale)]);
    h.graph();
    let saved = graph_file(&h, "notes.json");
    assert!(saved.contains("Solta.md"), "{saved}");
    assert!(
        !saved.contains("Sumiu") && !saved.contains("velho"),
        "{saved}"
    );
}

#[gpui_kit::test]
fn a_right_click_on_a_free_node_moves_nothing(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let before = h.cx.read(|cx| graph.read(cx).positions().to_vec());
    let at = h.node("Solta");
    h.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    h.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    settle(h.cx);
    assert_eq!(h.cx.read(|cx| graph.read(cx).positions().to_vec()), before);
}

#[gpui_kit::test]
fn clicking_a_missing_note_creates_and_opens_it(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    h.graph();
    let at = h.node("Sumida");
    h.cx.simulate_click(at, Modifiers::none());
    settle(h.cx);
    assert!(h.vault.path().join("Sumida.md").is_file());
    let shell = h.shell.clone();
    let open = h.cx.read(|cx| shell.read(cx).active_path());
    assert_eq!(open.unwrap().as_str(), "Sumida.md");
}

#[gpui_kit::test]
fn the_tags_and_properties_toggles_change_what_connects_the_notes(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            (
                "dia.md",
                "---\ntags: [Relatorio]\nProjetos: [Connectsys]\n---\n",
            ),
            ("Connectsys.md", ""),
        ],
    );
    let content = h.read("dia.md");
    let edges = |h: &mut Harness| {
        let graph = h.graph();
        graph.read_with(h.cx, |view, _| view.data().edges.len())
    };
    h.graph();
    // Propriedades ligadas e tags desligadas por padrão.
    assert_eq!((h.nodes().len(), edges(&mut h)), (2, 1));
    h.click("graph-tags");
    assert_eq!((h.nodes().len(), edges(&mut h)), (3, 2));
    h.click("graph-properties");
    assert_eq!((h.nodes().len(), edges(&mut h)), (3, 1));

    // "Cor por" agrupa e mostra a legenda; "nenhuma" tira.
    assert!(h.cx.debug_bounds("graph-legend").is_none());
    h.click("graph-color-tag");
    let graph = h.graph();
    assert_eq!(
        graph.read_with(h.cx, |view, _| view.data().groups.clone()),
        ["Relatorio"]
    );
    assert!(h.cx.debug_bounds("graph-legend").is_some());
    h.click("graph-color-none");
    assert!(h.cx.debug_bounds("graph-legend").is_none());

    // O clique numa tag filtra por ela.
    h.graph();
    let tag = h.node("#Relatorio");
    h.cx.simulate_click(tag, Modifiers::none());
    settle(h.cx);
    let graph = h.graph();
    let fields = graph.read_with(h.cx, |view, _| view.filter_fields());
    assert_eq!(
        fields[1].read_with(h.cx, |input, _| input.value().to_string()),
        "Relatorio"
    );
    assert_eq!(h.nodes().len(), 2);
    assert_eq!(h.read("dia.md"), content);
}

#[gpui_kit::test]
fn dragging_one_task_onto_another_writes_the_dependency(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            (
                "a.md",
                "# A\r\n\r\n- [ ] pintar\r\n  - [ ] comprar tinta\r\n",
            ),
            ("b.md", "- [ ] lixar\n\ntexto que fica\n"),
        ],
    );
    let graph = h.graph();
    h.click("graph-tasks");
    assert_eq!(h.cx.read(|cx| graph.read(cx).mode()), GraphMode::Tasks);
    assert_eq!(h.nodes(), ["comprar tinta", "lixar", "pintar"]);
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 1);

    // Arrastar sem Shift só move o nó.
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.drag(from, to);
    assert_eq!(h.read("b.md"), "- [ ] lixar\n\ntexto que fica\n");
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 1);
    let area = h.bounds("graph-area");
    let from = h.node("pintar");
    h.drag(from, point(area.left() + px(90.), area.top() + px(90.)));

    // "pintar" depende de "lixar": o id vai para uma nota, o dependsOn para a outra.
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.shift_drag(from, to);
    let (a, b) = (h.read("a.md"), h.read("b.md"));
    let id = b
        .split("[id:: ")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .expect("id");
    assert_eq!(
        a,
        format!("# A\r\n\r\n- [ ] pintar [dependsOn:: {id}]\r\n  - [ ] comprar tinta\r\n")
    );
    assert_eq!(b, format!("- [ ] lixar [id:: {id}]\n\ntexto que fica\n"));
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 2);
    // O aviso diz o que foi feito e deixa desfazer.
    let notice = h.cx.read(|cx| graph.read(cx).notice().cloned());
    assert!(notice.is_some_and(|text| text.contains("pintar") && text.contains("lixar")));
    assert!(h.cx.debug_bounds("graph-undo").is_some());

    // O caminho de volta fecharia um ciclo: aparece antes de soltar.
    let (from, to) = (h.node("lixar"), h.node("pintar"));
    let (button, shift) = (MouseButton::Left, Modifiers::shift());
    h.cx.simulate_mouse_down(from, button, shift);
    settle(h.cx);
    h.cx.simulate_mouse_move(to, button, shift);
    settle(h.cx);
    let preview = h.cx.read(|cx| graph.read(cx).link_preview());
    assert_eq!(preview, Some(LinkPreview::Cycle));
    h.cx.simulate_mouse_up(to, button, shift);
    settle(h.cx);
    assert!(h.cx.read(|cx| graph.read(cx).notice().is_some()));
    assert!(h.cx.debug_bounds("graph-undo").is_none());
    assert_eq!((h.read("a.md"), h.read("b.md")), (a.clone(), b.clone()));

    // O menu da aresta remove a dependência; o id fica na outra nota.
    let depends = h.cx.read(|cx| {
        let view = graph.read(cx);
        let data = view.data();
        let edge = data
            .edges
            .iter()
            .position(|edge| edge.style == EdgeStyle::Depends);
        edge.and_then(|edge| view.edge_middle(edge))
    });
    h.menu(depends.expect("dependência"), 1);
    let plain = "# A\r\n\r\n- [ ] pintar\r\n  - [ ] comprar tinta\r\n";
    assert_eq!(
        (h.read("a.md"), h.read("b.md")),
        (plain.to_owned(), b.clone())
    );
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 1);

    // Desfazer, no rodapé, tira o que acabou de ser criado.
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.shift_drag(from, to);
    assert_eq!(h.read("a.md"), a);
    h.click("graph-undo");
    assert_eq!(
        (h.read("a.md"), h.read("b.md")),
        (plain.to_owned(), b.clone())
    );
    assert!(h.cx.read(|cx| graph.read(cx).notice().is_none()));

    // O menu do nó também remove; o "Desfazer" some sozinho depois de um tempo.
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.shift_drag(from, to);
    h.cx.executor().advance_clock(Duration::from_secs(10));
    settle(h.cx);
    assert!(h.cx.read(|cx| graph.read(cx).notice().is_none()));
    let at = h.node("lixar");
    h.menu(at, 2);
    assert_eq!(
        (h.read("a.md"), h.read("b.md")),
        (plain.to_owned(), b.clone())
    );

    // Clicar abre a nota da tarefa na linha dela.
    let at = h.node("lixar");
    h.cx.simulate_click(at, Modifiers::none());
    settle(h.cx);
    let shell = h.shell.clone();
    let open = h.cx.read(|cx| shell.read(cx).active_path());
    assert_eq!(open.unwrap().as_str(), "b.md");
}

#[gpui_kit::test]
fn moving_the_camera_redraws_only_at_the_edge_or_when_it_stops(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let images = |h: &mut Harness| h.cx.read(|cx| graph.read(cx).images());
    let stop = |h: &mut Harness| {
        h.cx.executor().advance_clock(Duration::from_millis(150));
        settle(h.cx);
    };
    stop(&mut h);
    let first = images(&mut h);
    assert!(first > 0);

    // Um passo de lado ainda está dentro da margem do desenho.
    h.keys("left");
    assert_eq!(images(&mut h), first);
    stop(&mut h);
    assert_eq!(images(&mut h), first + 1);

    // Aproximar só amplia a imagem até a câmera parar.
    h.keys("+");
    h.keys("+");
    assert_eq!(images(&mut h), first + 1);
    stop(&mut h);
    assert_eq!(images(&mut h), first + 2);

    // Passar da margem não espera.
    let width = f32::from(h.bounds("graph-area").size.width);
    for _ in 0..=(width * 0.15 / 80.) as usize {
        h.keys("left");
    }
    assert!(images(&mut h) > first + 2);
}

#[gpui_kit::test]
fn a_filter_that_hides_everything_offers_to_clear_it(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    h.graph();
    let all = h.nodes();
    h.click("graph-field-search");
    h.type_text("nada disso");
    assert!(h.nodes().is_empty());
    h.click("graph-clear-filters");
    assert_eq!(h.nodes(), all);
}

#[gpui_kit::test]
fn a_drag_released_outside_the_graph_lets_go_of_the_node(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let area = h.bounds("graph-area");
    let corner = point(area.left() + px(40.), area.top() + px(40.));
    let from = h.node("Casa");
    let (button, none) = (MouseButton::Left, Modifiers::none());
    h.cx.simulate_mouse_down(from, button, none);
    h.cx.simulate_mouse_move(corner, button, none);
    settle(h.cx);
    // O botão foi solto fora: o próximo movimento chega sem ele.
    h.cx.simulate_mouse_move(corner, None::<MouseButton>, none);
    settle(h.cx);
    let casa = |h: &mut Harness| {
        h.cx.read(|cx| {
            let graph = graph.read(cx);
            let nodes = &graph.data().nodes;
            let at = nodes.iter().position(|node| node.label == "Casa").unwrap();
            graph.positions()[at]
        })
    };
    let dropped = casa(&mut h);
    assert!(
        !h.cx
            .read(|cx| (0..4).any(|node| graph.read(cx).is_pinned(node)))
    );
    // Outro nó reaquece o layout: um nó que não está preso volta a se mover.
    let other = h.node("Solta");
    h.menu(other, 1);
    assert_ne!(casa(&mut h), dropped);
}

#[gpui_kit::test]
fn rearranging_moves_the_free_nodes_and_keeps_the_pinned_ones(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let area = h.bounds("graph-area");
    let spot = |h: &mut Harness, label: &str| {
        h.cx.read(|cx| {
            let graph = graph.read(cx);
            let nodes = &graph.data().nodes;
            let at = nodes.iter().position(|node| node.label == label).unwrap();
            graph.positions()[at]
        })
    };
    let from = h.node("Solta");
    h.drag(from, point(area.left() + px(40.), area.top() + px(40.)));
    let casa = h.node("Casa");
    h.menu(casa, 1);
    let (free, pinned) = (spot(&mut h, "Solta"), spot(&mut h, "Casa"));
    h.click("graph-reorganize");
    assert_ne!(spot(&mut h, "Solta"), free);
    assert_eq!(spot(&mut h, "Casa"), pinned);
}

#[gpui_kit::test]
fn releasing_a_node_over_the_toolbar_also_lets_go(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    h.graph();
    let from = h.node("Casa");
    let over = h.bounds("graph-fit").center();
    h.drag(from, over);
    let saved = h.read(".scriba/graph/notes.json");
    assert!(saved.contains("Casa.md") && !saved.contains("pinned"));
}

fn previewing(h: &mut Harness) -> bool {
    let shell = h.shell.clone();
    h.cx.read(|cx| shell.read(cx).preview_visible())
}

fn wait_preview(h: &mut Harness) {
    h.cx.executor().advance_clock(Duration::from_millis(500));
    settle(h.cx);
}

#[gpui_kit::test]
fn hovering_a_note_node_previews_it_but_a_ghost_does_not(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    h.graph();
    let at = h.node("Sumida");
    h.cx.simulate_mouse_move(at, None, Modifiers::none());
    wait_preview(&mut h);
    assert!(!previewing(&mut h));

    let at = h.node("Solta");
    h.cx.simulate_mouse_move(at, None, Modifiers::none());
    wait_preview(&mut h);
    assert!(previewing(&mut h));

    let (button, none) = (MouseButton::Left, Modifiers::none());
    h.cx.simulate_mouse_down(at, button, none);
    settle(h.cx);
    assert!(!previewing(&mut h));
    h.cx.simulate_mouse_up(at, button, none);
}

#[gpui_kit::test]
fn leaving_the_area_from_a_node_cancels_the_pending_preview(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    h.graph();
    let at = h.node("Solta");
    h.cx.simulate_mouse_move(at, None, Modifiers::none());
    let toolbar = h.bounds("graph-fit").center();
    h.cx.simulate_mouse_move(toolbar, None, Modifiers::none());
    wait_preview(&mut h);
    assert!(!previewing(&mut h));
}

#[gpui_kit::test]
fn the_display_panel_collapses_and_the_zoom_corner_does_not_open_nodes(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    assert!(h.cx.debug_bounds("graph-ghosts").is_some());
    h.click("graph-display");
    assert!(h.cx.debug_bounds("graph-ghosts").is_none());
    h.click("graph-display");
    assert!(h.cx.debug_bounds("graph-ghosts").is_some());

    // Um nó sob o canto: o clique no zoom não o abre nem sai do grafo.
    let corner = h.cx.debug_bounds("graph-zoom-in").expect("zoom").center();
    let from = h.node("Solta");
    h.drag(from, corner);
    settle(h.cx);
    let before = h.cx.read(|cx| graph.read(cx).camera().zoom);
    let open = h.cx.read(|cx| h.shell.read(cx).active_path());
    h.click("graph-zoom-in");
    assert!(h.cx.read(|cx| graph.read(cx).camera().zoom) > before);
    h.click("graph-zoom-out");
    assert_eq!(h.cx.read(|cx| h.shell.read(cx).active_path()), open);
}

#[gpui_kit::test]
fn the_tasks_graph_keeps_its_legend_without_opening_the_panel(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[("a.md", "# A\n\n- [ ] pintar\n"), ("b.md", "- [ ] lixar\n")],
    );
    let _graph = h.graph();
    h.click("graph-tasks");
    // A legenda está no painel fixo, sem as opções das notas, e recolhe.
    assert!(h.cx.debug_bounds("graph-legend").is_some());
    assert!(h.cx.debug_bounds("graph-done").is_some());
    assert!(h.cx.debug_bounds("graph-ghosts").is_none());
    h.click("graph-display");
    assert!(h.cx.debug_bounds("graph-legend").is_none());
    h.click("graph-display");
    assert!(h.cx.debug_bounds("graph-legend").is_some());
}

#[gpui_kit::test]
fn a_new_task_card_does_not_cover_the_ones_already_placed(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] um\n- [ ] dois\n")]);
    let graph = h.graph();
    h.click("graph-tasks");
    settle(h.cx);
    let scan = h.services().scan.clone();
    h.cx.update(|_, cx| {
        scan.update(cx, |scan, cx| {
            let path = VaultPath::new("a.md").unwrap();
            scan.put(&path, "- [ ] zero\n- [ ] um\n- [ ] dois\n", cx);
        });
    });
    settle(h.cx);
    assert_eq!(h.nodes(), ["dois", "um", "zero"]);
    let spots = h.cx.read(|cx| graph.read(cx).positions().to_vec());
    for (i, a) in spots.iter().enumerate() {
        for b in &spots[i + 1..] {
            let apart = (a[0] - b[0]).abs() >= 220. || (a[1] - b[1]).abs() >= 56.;
            assert!(apart, "{a:?} cobre {b:?}");
        }
    }
}

#[gpui_kit::test]
fn the_box_on_a_task_card_checks_the_task(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] pintar\n")]);
    let graph = h.graph();
    h.click("graph-tasks");
    settle(h.cx);
    let center = h.node("pintar");
    let zoom = h.cx.read(|cx| graph.read(cx).camera().zoom);
    // A caixa fica a 14 px da borda esquerda do cartão de 220.
    let check = point(center.x - px((110. - 14. - 8.) * zoom), center.y);
    h.cx.simulate_click(check, Modifiers::none());
    settle(h.cx);
    assert!(h.read("a.md").starts_with("- [x] pintar"));
    let open = h.cx.read(|cx| h.shell.read(cx).active_path());
    assert!(open.is_none_or(|path| path.as_str() != "a.md"));
}
