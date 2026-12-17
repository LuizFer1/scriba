use super::*;

#[gpui_kit::test]
fn ime_composition_is_one_edit_with_utf16_offsets(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "👍 ");
    keys(cx, "ctrl-end");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            // Tecla morta: primeiro o acento em composição, depois a letra.
            editor.replace_and_mark_text_in_range(None, "´", Some(1..1), window, cx);
            assert_eq!(editor.marked_text_range(window, cx), Some(3..4));
            editor.replace_text_in_range(None, "á", window, cx);
            assert_eq!(editor.marked_text_range(window, cx), None);
            let selection = editor.selected_text_range(false, window, cx);
            assert_eq!(selection.map(|s| s.range), Some(4..4));
            let mut adjusted = None;
            assert_eq!(
                editor
                    .text_for_range(0..2, &mut adjusted, window, cx)
                    .as_deref(),
                Some("👍")
            );
        });
    });
    settle(cx);
    assert_eq!(text(&editor, cx), "👍 á");
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "👍 ");
}

#[gpui_kit::test]
fn accented_input_arrives_as_typed(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    type_text(cx, "á ã ç ê");
    assert_eq!(text(&editor, cx), "á ã ç ê");
}

#[gpui_kit::test]
fn tab_indents_lines(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "- a\n- b\n");
    keys(cx, "down tab");
    assert_eq!(text(&editor, cx), "- a\n\t- b\n");
    keys(cx, "shift-tab ctrl-a tab");
    assert_eq!(text(&editor, cx), "\t- a\n\t- b\n");
    keys(cx, "shift-tab");
    assert_eq!(text(&editor, cx), "- a\n- b\n");
}

#[gpui_kit::test]
fn external_reload_replaces_the_text_without_an_event(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "antigo texto longo");
    let events = events(&editor, cx);
    keys(cx, "ctrl-end");
    editor.update(cx, |editor, cx| editor.set_text("novo ç", cx));
    settle(cx);
    assert_eq!(text(&editor, cx), "novo ç");
    assert_eq!(cursor(&editor, cx), "novo ç".len());
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "novo ç");
    assert!(events.borrow().is_empty());
}

#[gpui_kit::test]
fn embeds_and_images_use_the_resolvers(cx: &mut TestAppContext) {
    let source = "![[nota]]\n\n![x](pasta/a%20b.png)\n\nfim";
    cx.update(gpui_kit::init);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let (editor, cx) = {
        let asked = asked.clone();
        let (editor, cx) = cx.add_window_view(move |window, cx| {
            let mut editor = MarkdownEditor::new(source, cx);
            let embeds = asked.clone();
            editor.set_embed_resolver(move |target| {
                embeds.borrow_mut().push(format!("embed:{target}"));
                Some("# Embutida\n\n- item".to_owned())
            });
            let images = asked.clone();
            editor.set_image_resolver(move |target| {
                images.borrow_mut().push(format!("imagem:{target}"));
                None
            });
            window.focus(&editor.focus_handle(cx), cx);
            editor
        });
        (editor, cx)
    };
    place(&editor, cx, "fim");
    assert!(asked.borrow().contains(&"embed:nota".to_owned()));
    assert!(asked.borrow().contains(&"imagem:pasta/a b.png".to_owned()));
    // Com o cursor no embed, volta o texto cru.
    set_cursor(&editor, cx, 3);
    position(&editor, cx, 3);
    assert_eq!(text(&editor, cx), source);
}

#[gpui_kit::test]
fn arrows_scroll_a_long_note_without_losing_the_column(cx: &mut TestAppContext) {
    let source = "abcdefgh

"
    .repeat(200);
    let (editor, cx) = open(cx, &source);
    let height = cx.update(|window, _| window.viewport_size().height);
    set_cursor(&editor, cx, 5);
    // Cada bloco ocupa uma linha de texto e uma em branco, de 10 bytes ao todo.
    for block in 1..=80 {
        keys(cx, "down down");
        assert_eq!(cursor(&editor, cx), block * 10 + 5, "bloco {block}");
        let at = cursor(&editor, cx);
        assert!(position(&editor, cx, at).y < height);
    }
    for block in (0..80).rev() {
        keys(cx, "up up");
        assert_eq!(cursor(&editor, cx), block * 10 + 5, "bloco {block}");
        let at = cursor(&editor, cx);
        assert!(position(&editor, cx, at).y > px(0.));
    }
}

/// Garante que a primeira letra de `word` não sai do lugar quando o cursor
/// entra na linha.
fn assert_reveal_keeps_x(editor: &Editor, cx: &mut VisualTestContext, word: &str) {
    let at = editor
        .read_with(cx, |editor, _| editor.text().find(word))
        .unwrap_or_else(|| panic!("texto sem {word:?}"));
    place(editor, cx, "fim");
    let hidden = position(editor, cx, at).x;
    set_cursor(editor, cx, at);
    let revealed = position(editor, cx, at).x;
    assert!(
        (revealed - hidden).abs() < px(1.),
        "{word}: {hidden:?} -> {revealed:?}"
    );
}

#[gpui_kit::test]
fn revealing_a_list_item_keeps_its_text_in_place(cx: &mut TestAppContext) {
    let source = "- item

- [ ] tarefa

1. um
  - filho

fim";
    let (editor, cx) = open(cx, source);
    for word in ["item", "tarefa", "um", "filho"] {
        assert_reveal_keeps_x(&editor, cx, word);
    }
}

#[gpui_kit::test]
fn revealing_headings_and_quotes_keeps_their_text_in_place(cx: &mut TestAppContext) {
    // Um parágrafo antes: o `# Título` do começo sobe para o alto da nota.
    let source = "abre

# h1

## h2

### h3

#### h4

##### h5

###### h6

> citada
> segunda

> > dupla

> - itemcitado

> ## titulocitado

fim";
    let (editor, cx) = open(cx, source);
    for word in [
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "citada",
        "segunda",
        "dupla",
        "itemcitado",
        "titulocitado",
    ] {
        assert_reveal_keeps_x(&editor, cx, word);
    }
}

#[gpui_kit::test]
fn remote_images_are_never_resolved(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    let source = "![a](https://exemplo.com/a.png)\n\ntexto ![b](https://exemplo.com/b.png)\n\nfim";
    let (editor, cx) = cx.add_window_view(move |_, cx| {
        let mut editor = MarkdownEditor::new(source, cx);
        editor.set_image_resolver(move |target| {
            seen.borrow_mut().push(target.to_owned());
            None
        });
        editor
    });
    settle(cx);
    assert!(asked.borrow().is_empty());
    assert_eq!(text(&editor, cx), source);
}

#[gpui_kit::test]
fn list_keys_continue_end_and_nest_items(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    type_text(cx, "- [ ] um");
    keys(cx, "enter");
    type_text(cx, "dois");
    keys(cx, "enter");
    keys(cx, "tab");
    assert_eq!(text(&editor, cx), "- [ ] um\n- [ ] dois\n\t- [ ] ");
    keys(cx, "shift-tab enter");
    assert_eq!(text(&editor, cx), "- [ ] um\n- [ ] dois\n");

    editor.update(cx, |editor, cx| editor.set_text("1. um", cx));
    settle(cx);
    keys(cx, "ctrl-end enter");
    assert_eq!(text(&editor, cx), "1. um\n2. ");
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), "1. um\n");
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "1. um\n2. ");

    editor.update(cx, |editor, cx| editor.set_text("> citação", cx));
    settle(cx);
    keys(cx, "ctrl-end shift-enter");
    assert_eq!(text(&editor, cx), "> citação\n");
    keys(cx, "ctrl-z enter");
    assert_eq!(text(&editor, cx), "> citação\n> ");
}

#[gpui_kit::test]
fn list_keys_leave_code_blocks_alone(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "```\n- a\n> b\n```\n");
    place(&editor, cx, "\n> b");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), "```\n- a\n\n> b\n```\n");
    keys(cx, "ctrl-z");
    set_cursor(&editor, cx, "```\n- ".len());
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), "```\n-a\n> b\n```\n");
    keys(cx, "ctrl-z tab");
    assert_eq!(text(&editor, cx), "```\n- \ta\n> b\n```\n");
}

fn advance(cx: &mut VisualTestContext, milliseconds: u64) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(milliseconds));
    settle(cx);
}

fn caret_shown(editor: &Editor, cx: &mut VisualTestContext) -> bool {
    editor.read_with(cx, |editor, _| editor.caret_visible())
}

#[gpui_kit::test]
fn the_caret_blinks_only_while_idle(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "texto");
    cx.update(|window, _| window.activate_window());
    settle(cx);
    assert!(caret_shown(&editor, cx));
    advance(cx, 550);
    assert!(!caret_shown(&editor, cx));
    advance(cx, 550);
    assert!(caret_shown(&editor, cx));
    advance(cx, 550);
    assert!(!caret_shown(&editor, cx));
    // Digitar mostra o cursor na hora e reinicia a espera.
    type_text(cx, "a");
    assert!(caret_shown(&editor, cx));
    advance(cx, 300);
    keys(cx, "right");
    advance(cx, 300);
    assert!(caret_shown(&editor, cx));
    advance(cx, 300);
    assert!(!caret_shown(&editor, cx));

    // Sem edição possível não há o que piscar.
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    advance(cx, 550);
    assert!(caret_shown(&editor, cx));
}

#[gpui_kit::test]
fn dragging_past_the_edge_scrolls_and_extends_the_selection(cx: &mut TestAppContext) {
    let source = long_note(400);
    let (editor, cx) = open(cx, &source);
    let height = cx.update(|window, _| window.viewport_size().height);
    let line_of = |offset: usize| source[..offset].matches('\n').count();
    let head = |editor: &Editor, cx: &mut VisualTestContext| line_of(cursor(editor, cx));

    let from = position(&editor, cx, 3);
    let below = point(from.x, height + px(40.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_move(below, Some(MouseButton::Left), Modifiers::default());
    settle(cx);
    let first = head(&editor, cx);
    // O ponteiro fica parado: quem rola é o temporizador.
    for _ in 0..60 {
        advance(cx, 20);
    }
    let later = head(&editor, cx);
    assert!(later > first + 20, "{first} -> {later}");
    assert_eq!(editor.read_with(cx, |e, _| e.selection().start), 3);

    // Para cima, volta.
    let above = point(from.x, px(-40.));
    cx.simulate_mouse_move(above, Some(MouseButton::Left), Modifiers::default());
    settle(cx);
    for _ in 0..60 {
        advance(cx, 20);
    }
    assert!(head(&editor, cx) < later - 20);

    cx.simulate_mouse_up(above, MouseButton::Left, Modifiers::default());
    settle(cx);
    let released = cursor(&editor, cx);
    for _ in 0..20 {
        advance(cx, 20);
    }
    assert_eq!(cursor(&editor, cx), released);
}

#[gpui_kit::test]
fn the_caret_line_keeps_its_bullet_in_live_preview(cx: &mut TestAppContext) {
    let source = "a\n\n- um **b**\n";
    let (editor, cx) = open(cx, source);
    set_cursor(&editor, cx, source.len() - 2);
    settle(cx);
    let shown = editor.read_with(cx, |editor, _| editor.displayed_texts());
    assert!(shown.iter().any(|text| text == "um **b**"), "{shown:?}");
    assert!(
        !shown.iter().any(|text| text.starts_with("- ")),
        "{shown:?}"
    );
    // Para trás a partir do texto, o cursor pula o marcador.
    set_cursor(&editor, cx, "a\n\n- ".len());
    keys(cx, "left");
    assert_eq!(cursor(&editor, cx), "a\n".len());
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    set_cursor(&editor, cx, source.len() - 2);
    settle(cx);
    let shown = editor.read_with(cx, |editor, _| editor.displayed_texts());
    assert!(
        shown.iter().any(|text| text.starts_with("- um")),
        "{shown:?}"
    );
}
