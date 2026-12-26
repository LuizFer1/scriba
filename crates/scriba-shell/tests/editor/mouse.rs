use super::*;

#[gpui_kit::test]
fn markers_are_hidden_outside_the_caret_block(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "## Título\n\ntexto **forte**\n\nfim");
    let hash = 0;
    let title = "## ".len();
    place(&editor, cx, "fim");
    let hidden = |editor: &Editor, cx: &mut VisualTestContext, from, to| {
        position(editor, cx, from).x == position(editor, cx, to).x
    };
    let strong = "## Título\n\ntexto ".len();
    assert!(hidden(&editor, cx, hash, title), "'## ' deveria sumir");
    assert!(
        hidden(&editor, cx, strong, strong + 2),
        "'**' deveria sumir"
    );

    set_cursor(&editor, cx, title);
    assert!(!hidden(&editor, cx, hash, title), "'## ' deveria aparecer");
    assert!(hidden(&editor, cx, strong, strong + 2));

    set_cursor(&editor, cx, strong);
    assert!(hidden(&editor, cx, hash, title));
    assert!(!hidden(&editor, cx, strong, strong + 2));

    // No modo Fonte tudo aparece; no de Leitura, nada.
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    settle(cx);
    assert!(!hidden(&editor, cx, hash, title));
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert!(hidden(&editor, cx, strong, strong + 2));
}

#[gpui_kit::test]
fn clicks_place_the_caret_in_hidden_and_wrapped_text(cx: &mut TestAppContext) {
    let paragraph = "palavra ".repeat(20);
    let source = format!("# Um\n\n**negrito** aqui\n\n{paragraph}\n\n- item");
    let (editor, cx) = open(cx, &source);
    narrow(&editor, cx);
    place(&editor, cx, "item");

    // Bloco escondido: o clique cai no texto certo, depois dos marcadores.
    let target = source.find("grito").expect("alvo");
    let at = position(&editor, cx, target);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), target);

    // Linha quebrada.
    let target = source.find(&paragraph).expect("alvo") + 8 * 9 + 3;
    let at = position(&editor, cx, target);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), target);

    // Item de lista.
    let target = source.find("item").expect("alvo") + 2;
    let at = position(&editor, cx, target);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), target);

    // Abaixo do último bloco vai para o fim.
    let height = cx.update(|window, _| window.viewport_size().height);
    click(cx, point(px(400.), height - px(4.)));
    assert_eq!(cursor(&editor, cx), source.len());
}

#[gpui_kit::test]
fn clicks_reach_table_cells(cx: &mut TestAppContext) {
    let source = "| a | b |\n|---|---|\n| um | **dois** |\n\nfim";
    let (editor, cx) = open(cx, source);
    place(&editor, cx, "fim");
    let target = source.find("ois").expect("alvo");
    let at = position(&editor, cx, target);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), target);
    // Com o cursor dentro, a tabela vira texto cru e continua editável.
    type_text(cx, "X");
    assert_eq!(text(&editor, cx), source.replace("dois", "dXois"));
}

#[gpui_kit::test]
fn dragging_and_shift_clicking_select_text(cx: &mut TestAppContext) {
    let source = "primeira linha\n\nsegunda linha";
    let (editor, cx) = open(cx, source);
    let from = position(&editor, cx, 3);
    let to_offset = source.find("segunda").expect("alvo") + 4;
    let to = position(&editor, cx, to_offset);

    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    settle(cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(selected(&editor, cx), source[3..to_offset]);

    // Soltar o botão encerra o arrasto.
    cx.simulate_mouse_move(from, None::<MouseButton>, Modifiers::default());
    settle(cx);
    assert_eq!(selected(&editor, cx), source[3..to_offset]);

    keys(cx, "ctrl-home");
    let at = position(&editor, cx, 8);
    cx.simulate_click(at, Modifiers::shift());
    settle(cx);
    assert_eq!(selected(&editor, cx), "primeira");
}

#[gpui_kit::test]
fn double_and_triple_click_select_word_and_line(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um dois três\nquatro");
    let at = position(&editor, cx, 5);
    for (count, expected) in [(2, "dois"), (3, "um dois três")] {
        cx.simulate_event(gpui_kit::MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count: count,
            first_mouse: false,
        });
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        settle(cx);
        assert_eq!(selected(&editor, cx), expected);
    }
}

#[gpui_kit::test]
fn copy_cut_and_paste(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um **dois** três\r\n");
    keys(cx, "ctrl-shift-right ctrl-c");
    let clipboard = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(clipboard.as_deref(), Some("um"));

    keys(cx, "end");
    keys(cx, "ctrl-v");
    assert_eq!(text(&editor, cx), "um **dois** trêsum\r\n");

    keys(cx, "shift-home ctrl-x");
    assert_eq!(text(&editor, cx), "\r\n");
    keys(cx, "ctrl-v ctrl-v");
    assert_eq!(
        text(&editor, cx),
        "um **dois** trêsumum **dois** trêsum\r\n"
    );

    // O que vem de fora segue as quebras do documento.
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("a\nb".to_owned())));
    keys(cx, "ctrl-a ctrl-v");
    assert_eq!(text(&editor, cx), "a\r\nb");
}

#[gpui_kit::test]
fn undo_and_redo_from_the_keyboard(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "início");
    keys(cx, "ctrl-end");
    type_text(cx, " um dois");
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "início um ");
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(text(&editor, cx), "início");
    keys(cx, "ctrl-y ctrl-shift-z ctrl-y");
    assert_eq!(text(&editor, cx), "início um dois");
    assert_eq!(cursor(&editor, cx), "início um dois".len());
}

#[gpui_kit::test]
fn clicking_a_checkbox_toggles_the_task(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "intro\n\n- [ ] a\n- [x] b\n");
    let events = events(&editor, cx);
    // Unidades: 0 intro, 1 linha em branco, 2 e 3 as tarefas.
    let first = cx.debug_bounds("task-2").expect("checkbox");
    click(cx, first.center());
    assert_eq!(text(&editor, cx), "intro\n\n- [x] a\n- [x] b\n");
    assert_eq!(cursor(&editor, cx), 0, "marcar não move o cursor");
    let second = cx.debug_bounds("task-3").expect("checkbox");
    click(cx, second.center());
    assert_eq!(text(&editor, cx), "intro\n\n- [x] a\n- [ ] b\n");

    let toggles: Vec<_> = events
        .borrow()
        .iter()
        .filter(|event| **event != MarkdownEditorEvent::Changed)
        .cloned()
        .collect();
    assert_eq!(
        toggles,
        [
            MarkdownEditorEvent::TaskToggled {
                offset: "intro\n\n- [".len(),
                done: true
            },
            MarkdownEditorEvent::TaskToggled {
                offset: "intro\n\n- [ ] a\n- [".len(),
                done: false
            },
        ]
    );
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(text(&editor, cx), "intro\n\n- [ ] a\n- [x] b\n");
}

#[gpui_kit::test]
fn reference_links_are_rendered_and_clickable(cx: &mut TestAppContext) {
    let source = "[um][ref] fim\n\n- [Ref][]\n\n| [tres][ref] |\n|---|\n| ref |\n\n[ref]: http://exemplo.com\n\ncursor";
    let (editor, cx) = open(cx, source);
    let events = events(&editor, cx);
    place(&editor, cx, "cursor");

    for needle in ["um", "Ref", "tres"] {
        let inside = source.find(needle).expect("alvo") + 1;
        let at = position(&editor, cx, inside);
        click(cx, at);
    }
    let expected = MarkdownEditorEvent::LinkClicked("http://exemplo.com".to_owned());
    assert_eq!(*events.borrow(), vec![expected.clone(); 3]);

    // A definição digitada depois vale para o que já estava na tela.
    let definition = source.find("[ref]: ").expect("definição");
    editor.update(cx, |editor, cx| {
        editor.select(definition..definition + 1, cx)
    });
    keys(cx, "delete");
    place(&editor, cx, "cursor");
    events.borrow_mut().clear();
    let at = position(&editor, cx, 2);
    click(cx, at);
    assert_eq!(*events.borrow(), [], "sem definição não é link");

    set_cursor(&editor, cx, definition);
    type_text(cx, "[");
    place(&editor, cx, "cursor");
    assert_eq!(text(&editor, cx), source);
    events.borrow_mut().clear();
    for needle in ["um", "tres"] {
        let inside = source.find(needle).expect("alvo") + 1;
        let at = position(&editor, cx, inside);
        click(cx, at);
    }
    assert_eq!(*events.borrow(), vec![expected; 2]);
}

#[gpui_kit::test]
fn clicking_a_rendered_link_reports_its_target(cx: &mut TestAppContext) {
    let source = "[site](http://exemplo.com) e [[Outra nota|apelido]] fim\n\ncursor";
    let (editor, cx) = open(cx, source);
    let events = events(&editor, cx);
    let before = place(&editor, cx, "cursor");

    let at = position(&editor, cx, 2);
    click(cx, at);
    let wiki = source.find("apelido").expect("apelido") + 2;
    let at = position(&editor, cx, wiki);
    click(cx, at);
    assert_eq!(
        *events.borrow(),
        [
            MarkdownEditorEvent::LinkClicked("http://exemplo.com".to_owned()),
            MarkdownEditorEvent::WikiLinkClicked("Outra nota".to_owned()),
        ]
    );
    assert_eq!(cursor(&editor, cx), before);

    // Fora do link, o clique só move o cursor.
    let end = source.find("fim").expect("fim") + 2;
    let at = position(&editor, cx, end);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), end);
    assert_eq!(events.borrow().len(), 2);

    // Com o bloco revelado, clicar no link edita; Ctrl+clique segue.
    let at = position(&editor, cx, 2);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), 2);
    assert_eq!(events.borrow().len(), 2);
    let at = position(&editor, cx, 3);
    cx.simulate_click(at, Modifiers::control());
    settle(cx);
    assert_eq!(events.borrow().len(), 3);
}

#[gpui_kit::test]
fn reading_mode_never_edits(cx: &mut TestAppContext) {
    let source = "- [ ] tarefa\n\ntexto";
    let (editor, cx) = open(cx, source);
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    type_text(cx, "abc");
    keys(cx, "enter backspace delete tab ctrl-a ctrl-x ctrl-v ctrl-z");
    let checkbox = cx.debug_bounds("task-0").expect("checkbox");
    click(cx, checkbox.center());
    assert_eq!(text(&editor, cx), source);
    keys(cx, "ctrl-a ctrl-c");
    let clipboard = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(clipboard.as_deref(), Some(source));
}

#[gpui_kit::test]
fn hovering_a_missing_link_shows_the_hint(cx: &mut TestAppContext) {
    let source = "[[Fantasma]] e texto\n\ncursor";
    let (editor, cx) = open(cx, source);
    editor.update(cx, |editor, _| editor.set_link_resolver(|_, _, _| false));
    place(&editor, cx, "cursor");
    let hint = |editor: &Editor, cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| editor.link_hint_visible())
    };

    let on_link = position(&editor, cx, 4);
    cx.simulate_mouse_move(on_link, None, Modifiers::default());
    settle(cx);
    assert!(hint(&editor, cx));

    let away = position(&editor, cx, source.find("texto").expect("texto") + 1);
    cx.simulate_mouse_move(away, None, Modifiers::default());
    settle(cx);
    assert!(!hint(&editor, cx));

    cx.simulate_mouse_move(on_link, None, Modifiers::default());
    settle(cx);
    assert!(hint(&editor, cx));
    cx.simulate_mouse_move(point(px(-50.), px(-50.)), None, Modifiers::default());
    settle(cx);
    assert!(!hint(&editor, cx));

    cx.simulate_mouse_move(on_link, None, Modifiers::default());
    settle(cx);
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: on_link,
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-5.))),
        ..Default::default()
    });
    settle(cx);
    assert!(!hint(&editor, cx));
}

#[gpui_kit::test]
fn a_missing_link_inside_an_embed_does_not_mark_the_host_link(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (editor, cx) = cx.add_window_view(|window, cx| {
        let mut editor = MarkdownEditor::new("[[Existe]]\n\n![[Outra]]", cx);
        editor.set_embed_resolver(|_| Some("[[Fantasma]] longo".to_owned()));
        editor.set_link_resolver(|target, _, _| target == "Existe");
        window.focus(&editor.focus_handle(cx), cx);
        editor
    });
    settle(cx);
    let on_link = position(&editor, cx, 4);
    cx.simulate_mouse_move(on_link, None, Modifiers::default());
    settle(cx);
    assert!(!editor.read_with(cx, |editor, _| editor.link_hint_visible()));
}

fn hovered(events: &Rc<RefCell<Vec<MarkdownEditorEvent>>>) -> Vec<String> {
    events
        .borrow()
        .iter()
        .map(|event| match event {
            MarkdownEditorEvent::LinkHovered { target, .. } => format!("hover {target}"),
            MarkdownEditorEvent::HoverEnded => "ended".to_owned(),
            _ => "other".to_owned(),
        })
        .filter(|event| event != "other")
        .collect()
}

#[gpui_kit::test]
fn hovering_an_internal_link_in_reading_emits_once(cx: &mut TestAppContext) {
    let source = "[[Nota|apelido]] e texto longo\n\ncursor";
    let (editor, cx) = open(cx, source);
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    let events = events(&editor, cx);
    let on_link = position(&editor, cx, 4);
    cx.simulate_mouse_move(on_link, None, Modifiers::default());
    settle(cx);
    assert_eq!(hovered(&events), ["hover Nota"]);

    let inside = position(&editor, cx, 8);
    cx.simulate_mouse_move(inside, None, Modifiers::default());
    settle(cx);
    assert_eq!(hovered(&events), ["hover Nota"], "não repete");

    let away = position(&editor, cx, source.find("texto").expect("texto") + 1);
    cx.simulate_mouse_move(away, None, Modifiers::default());
    settle(cx);
    assert_eq!(hovered(&events), ["hover Nota", "ended"]);
}

#[gpui_kit::test]
fn hovering_a_link_in_live_needs_ctrl(cx: &mut TestAppContext) {
    let source = "[[Nota]] e texto\n\ncursor";
    let (editor, cx) = open(cx, source);
    place(&editor, cx, "cursor");
    let events = events(&editor, cx);
    let on_link = position(&editor, cx, 4);
    cx.simulate_mouse_move(on_link, None, Modifiers::default());
    settle(cx);
    assert!(hovered(&events).is_empty());

    let ctrl = cx.update(|_, cx| Modifiers::secondary_key(cx));
    cx.simulate_modifiers_change(ctrl);
    settle(cx);
    assert_eq!(hovered(&events), ["hover Nota"]);
    cx.simulate_modifiers_change(Modifiers::default());
    settle(cx);
    assert_eq!(hovered(&events), ["hover Nota", "ended"]);
}

#[gpui_kit::test]
fn missing_links_emit_hover_and_keep_the_hint(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "[[Fantasma]] e texto");
    editor.update(cx, |editor, cx| {
        editor.set_link_resolver(|_, _, _| false);
        editor.set_mode(EditorMode::Reading, cx);
    });
    settle(cx);
    let events = events(&editor, cx);
    let missing = position(&editor, cx, 4);
    cx.simulate_mouse_move(missing, None, Modifiers::default());
    settle(cx);
    assert!(editor.read_with(cx, |editor, _| editor.link_hint_visible()));
    // O workspace decide: arquivo ausente não abre prévia; bloco ausente, sim.
    assert_eq!(hovered(&events), ["hover Fantasma"]);
}

#[gpui_kit::test]
fn external_urls_do_not_emit_hover(cx: &mut TestAppContext) {
    let source = "[[Nota]] e [site](https://exemplo.com) texto";
    let (editor, cx) = open(cx, source);
    editor.update(cx, |editor, cx| {
        editor.set_link_resolver(|target, _, _| target.contains(':') || target == "Nota");
        editor.set_mode(EditorMode::Reading, cx);
    });
    settle(cx);
    let events = events(&editor, cx);
    let external = position(&editor, cx, source.find("site").expect("site") + 1);
    cx.simulate_mouse_move(external, None, Modifiers::default());
    settle(cx);
    assert!(hovered(&events).is_empty());
    assert!(!editor.read_with(cx, |editor, _| editor.link_hint_visible()));
    let internal = position(&editor, cx, 4);
    cx.simulate_mouse_move(internal, None, Modifiers::default());
    settle(cx);
    assert_eq!(hovered(&events), ["hover Nota"]);
}

#[gpui_kit::test]
fn hover_ends_on_click_edit_scroll_and_leaving(cx: &mut TestAppContext) {
    let source = "[[Nota]] e texto longo";
    for step in 0..4 {
        let (editor, cx) = open(cx, source);
        editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
        settle(cx);
        let events = events(&editor, cx);
        let on_link = position(&editor, cx, 4);
        cx.simulate_mouse_move(on_link, None, Modifiers::default());
        settle(cx);
        let anchor = events.borrow().iter().find_map(|event| match event {
            MarkdownEditorEvent::LinkHovered { anchor, origin, .. } => {
                assert_eq!(*origin, None);
                Some(*anchor)
            }
            _ => None,
        });
        assert!(anchor.expect("anunciou").contains(&on_link));
        match step {
            0 => cx.simulate_click(on_link, Modifiers::default()),
            1 => editor.update(cx, |editor, cx| editor.set_text("outro", cx)),
            2 => cx.simulate_event(gpui_kit::ScrollEvent {
                position: on_link,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-5.))),
                ..Default::default()
            }),
            _ => cx.simulate_mouse_move(point(px(-50.), px(-50.)), None, Modifiers::default()),
        }
        settle(cx);
        assert_eq!(
            hovered(&events).last().map(String::as_str),
            Some("ended"),
            "passo {step}"
        );
    }
}

#[gpui_kit::test]
fn hovering_a_link_in_an_embed_reports_its_origin(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (editor, cx) = cx.add_window_view(|window, cx| {
        let mut editor = MarkdownEditor::new("![[Nota]]\n\nfim", cx);
        editor.set_embed_resolver(|_| {
            Some(scriba_shell::editor::EmbedSource {
                text: "[[Outra]] longo".to_owned(),
                origin: scriba_core::vault::VaultPath::new("Nota.md").ok(),
            })
        });
        window.focus(&editor.focus_handle(cx), cx);
        editor
    });
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    let events = events(&editor, cx);
    let embed = cx.debug_bounds("embed-1").expect("embed");
    let on_link = embed.origin + point(px(30.), px(10.));
    cx.simulate_mouse_move(on_link, None, Modifiers::default());
    settle(cx);
    let found = events.borrow().iter().find_map(|event| match event {
        MarkdownEditorEvent::LinkHovered {
            target,
            origin,
            anchor,
            ..
        } => Some((target.clone(), origin.clone(), *anchor)),
        _ => None,
    });
    let (target, origin, anchor) = found.expect("anunciou");
    assert_eq!(target, "Outra");
    assert_eq!(origin.as_ref().map(|path| path.as_str()), Some("Nota.md"));
    assert!(embed.contains(&anchor.origin));
}
