use super::*;

fn status(editor: &Editor, cx: &mut VisualTestContext) -> Option<(usize, usize)> {
    editor.read_with(cx, |editor, _| editor.find_status())
}

fn click_on(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} não foi desenhado"));
    click(cx, bounds.center());
}

#[gpui_kit::test]
fn find_walks_through_matches(cx: &mut TestAppContext) {
    let source = "Ação aqui\n\n**ação** ali\n\nfim AÇÃO";
    let (editor, cx) = open(cx, source);
    let at = |nth: usize| {
        source
            .to_lowercase()
            .match_indices("ação")
            .nth(nth)
            .map(|m| m.0)
    };

    keys(cx, "ctrl-f");
    type_text(cx, "ação");
    assert_eq!(status(&editor, cx), Some((1, 3)));
    assert_eq!(selected(&editor, cx), "Ação");
    keys(cx, "enter");
    assert_eq!(status(&editor, cx), Some((2, 3)));
    assert_eq!(Some(cursor(&editor, cx)), at(1).map(|at| at + "ação".len()));
    keys(cx, "enter enter");
    assert_eq!(status(&editor, cx), Some((1, 3)));
    keys(cx, "shift-enter");
    assert_eq!(status(&editor, cx), Some((3, 3)));
    keys(cx, "f3");
    assert_eq!(status(&editor, cx), Some((1, 3)));
    keys(cx, "shift-f3");
    assert_eq!(status(&editor, cx), Some((3, 3)));

    click_on(cx, "find-case");
    assert_eq!(status(&editor, cx), Some((1, 1)));
    assert_eq!(selected(&editor, cx), "ação");

    // Escape fecha e devolve o teclado à nota, que não mudou.
    keys(cx, "escape");
    assert_eq!(status(&editor, cx), None);
    assert_eq!(text(&editor, cx), source);
    keys(cx, "ctrl-home");
    type_text(cx, "x");
    assert_eq!(text(&editor, cx), format!("x{source}"));
}

#[gpui_kit::test]
fn typing_in_the_search_field_never_edits_the_note(cx: &mut TestAppContext) {
    let source = "- um\n- dois";
    let (editor, cx) = open(cx, source);
    keys(cx, "ctrl-f");
    type_text(cx, "nada");
    let caret = cursor(&editor, cx);
    keys(cx, "left right up down home end");
    assert_eq!(cursor(&editor, cx), caret);
    keys(cx, "backspace tab shift-tab ctrl-z ctrl-a delete");
    assert_eq!(text(&editor, cx), source);
    assert_eq!(status(&editor, cx), Some((0, 0)));
}

#[gpui_kit::test]
fn replace_one_or_all_with_a_single_undo_step(cx: &mut TestAppContext) {
    let source = "um gato\r\n\r\ngato e **gato**";
    let (editor, cx) = open(cx, source);
    let events = events(&editor, cx);
    keys(cx, "ctrl-h");
    type_text(cx, "gato");
    click_on(cx, "find-replacement");
    type_text(cx, "cão");
    click_on(cx, "find-replace-one");
    assert_eq!(text(&editor, cx), "um cão\r\n\r\ngato e **gato**");
    assert_eq!(status(&editor, cx), Some((1, 2)));
    click_on(cx, "find-replace-all");
    assert_eq!(text(&editor, cx), "um cão\r\n\r\ncão e **cão**");
    assert_eq!(status(&editor, cx), Some((0, 0)));
    assert_eq!(events.borrow().len(), 2);
    keys(cx, "escape ctrl-z");
    assert_eq!(text(&editor, cx), "um cão\r\n\r\ngato e **gato**");
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), source);
}

#[gpui_kit::test]
fn reading_mode_searches_but_does_not_replace(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "gato gato");
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    keys(cx, "ctrl-h");
    type_text(cx, "gato");
    assert_eq!(status(&editor, cx), Some((1, 2)));
    assert!(cx.debug_bounds("find-replace-all").is_none());
}

#[gpui_kit::test]
fn format_commands_edit_the_selection_in_one_step(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        cx,
        "um dois três

outra",
    );
    let events = events(&editor, cx);
    let at = place(&editor, cx, "dois");
    editor.update(cx, |editor, cx| editor.select(at..at + 4, cx));
    editor.update(cx, |editor, cx| editor.format(Format::Bold, cx));
    settle(cx);
    assert_eq!(
        text(&editor, cx),
        "um **dois** três

outra"
    );
    assert_eq!(selected(&editor, cx), "dois");
    assert_eq!(*events.borrow(), [MarkdownEditorEvent::Changed]);

    // Alternar de novo desfaz a marcação; o teclado desfaz um passo por vez.
    editor.update(cx, |editor, cx| editor.format(Format::Bold, cx));
    settle(cx);
    assert_eq!(
        text(&editor, cx),
        "um dois três

outra"
    );
    keys(cx, "ctrl-z");
    assert_eq!(
        text(&editor, cx),
        "um **dois** três

outra"
    );
    keys(cx, "ctrl-z");
    assert_eq!(
        text(&editor, cx),
        "um dois três

outra"
    );

    place(&editor, cx, "outra");
    editor.update(cx, |editor, cx| editor.format(Format::TaskList, cx));
    settle(cx);
    type_text(cx, "nova ");
    assert_eq!(
        text(&editor, cx),
        "um dois três

- [ ] nova outra"
    );
}

#[gpui_kit::test]
fn reading_mode_ignores_format_commands(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um dois");
    editor.update(cx, |editor, cx| {
        editor.set_mode(EditorMode::Reading, cx);
        editor.select(0..2, cx);
        editor.format(Format::Italic, cx);
        editor.format(Format::Heading(1), cx);
    });
    settle(cx);
    assert_eq!(text(&editor, cx), "um dois");
}

gpui_kit::actions!(editor_test, [CloseApp]);

/// O editor dentro de um app que também usa o Escape.
struct App {
    editor: Editor,
    closed: Rc<RefCell<usize>>,
}

impl Render for App {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let closed = self.closed.clone();
        div()
            .size_full()
            .key_context("App")
            .on_action(move |_: &CloseApp, _, _| *closed.borrow_mut() += 1)
            .child(self.editor.clone())
    }
}

#[gpui_kit::test]
fn escape_reaches_the_app_when_the_search_is_closed(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let closed = Rc::new(RefCell::new(0));
    let sink = closed.clone();
    let (_app, cx) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| MarkdownEditor::new("texto", cx));
        window.focus(&editor.focus_handle(cx), cx);
        cx.bind_keys([KeyBinding::new("escape", CloseApp, Some("App"))]);
        App {
            editor,
            closed: sink,
        }
    });
    settle(cx);
    keys(cx, "escape");
    assert_eq!(*closed.borrow(), 1);
    // Com a busca aberta, o primeiro Escape é dela.
    keys(cx, "ctrl-f");
    keys(cx, "escape");
    assert_eq!(*closed.borrow(), 1);
    keys(cx, "escape");
    assert_eq!(*closed.borrow(), 2);
}

#[gpui_kit::test]
fn next_match_starts_from_where_the_cursor_was_moved(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        cx,
        "um a
dois a
três a
fim",
    );
    keys(cx, "ctrl-f");
    type_text(cx, "a");
    assert_eq!(status(&editor, cx), Some((1, 3)));
    place(&editor, cx, "fim");
    keys(cx, "shift-f3");
    assert_eq!(status(&editor, cx), Some((3, 3)));
    place(&editor, cx, "dois");
    keys(cx, "f3");
    assert_eq!(status(&editor, cx), Some((2, 3)));
}

#[gpui_kit::test]
fn frontmatter_shows_as_properties_until_the_caret_enters_it(cx: &mut TestAppContext) {
    const NOTE: &str = "---
title: Ata
tags: [a, b]
---
Primeira linha
";
    let (editor, cx) = open(cx, NOTE);
    let body = NOTE.find("Primeira").unwrap();
    // Abre com o cursor no corpo, e o bloco como propriedades.
    assert_eq!(cursor(&editor, cx), body);
    let shown = cx.debug_bounds("properties").expect("propriedades");

    // Um clique no bloco, fora dos controles, revela o YAML.
    click(
        cx,
        shown.origin + point(px(20.), shown.size.height - px(6.)),
    );
    assert!(cursor(&editor, cx) < body);
    assert!(cx.debug_bounds("properties").is_none());

    // Voltando ao corpo, subir entra nos campos; o bloco segue como propriedades.
    set_cursor(&editor, cx, body);
    assert!(cx.debug_bounds("properties").is_some());
    keys(cx, "up");
    assert_eq!(cursor(&editor, cx), body);
    assert!(cx.debug_bounds("properties").is_some());
    assert_eq!(text(&editor, cx), NOTE);

    // Em leitura continuam sendo propriedades.
    set_cursor(&editor, cx, 4);
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert!(cx.debug_bounds("properties").is_some());
}

#[gpui_kit::test]
fn vault_search_marks_keep_the_text_color_over_a_link(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "ini\n\nTexto do [[Alvo]] aqui\n\nfim\n");
    set_cursor(&editor, cx, 0);
    // Com o cursor longe, a linha não se revela: o link aparece só como "Alvo".
    let at = editor.read_with(cx, |editor, _| editor.text().find("Alvo").unwrap());
    editor.update(cx, |editor, cx| {
        editor.mark_found(std::iter::once(at..at + 4).collect(), cx)
    });
    settle(cx);
    let foreground = cx.update(|_, cx| gpui_kit::component::ActiveTheme::theme(cx).foreground);
    let leaves = editor.read_with(cx, |editor, _| editor.leaf_styles());
    let leaf = leaves
        .iter()
        .find(|leaf| leaf.text == "Texto do Alvo aqui")
        .expect("leaf");
    // A cor do link vem antes; a da marca, por cima, vale.
    assert_eq!(leaf.colors.last(), Some(&(9..13, foreground)));
}
