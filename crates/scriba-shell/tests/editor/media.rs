use super::*;

fn long_due(field: &InlineField, context: &ChipContext) -> Chip {
    let mut chip = written(field, context);
    if field.name == "due" {
        chip.text = format!("prazo\u{a0}para\u{a0}entregar\u{a0}{}", field.value);
        chip.alert = !context.done && scriba_core::preview::is_past(&field.value, context.today);
    }
    chip
}

#[gpui_kit::test]
fn task_fields_show_as_chips_outside_the_task_line(cx: &mut TestAppContext) {
    let source =
        "- [ ] pagar [due:: 2000-01-01] [priority:: high] fim\n\n- [ ] [id:: x] depois\n\ncursor";
    let (editor, cx) = open(cx, source);
    let field = source.find("[due").expect("campo");
    let after = source.find(" [priority").expect("campo");
    let end = source.find("fim").expect("fim");
    editor.update(cx, |editor, cx| editor.set_inline_fields(Some(FIELDS), cx));
    place(&editor, cx, "cursor");

    let width = |editor: &Editor, cx: &mut VisualTestContext| {
        position(editor, cx, after).x - position(editor, cx, field).x
    };
    let chip = width(&editor, cx);
    // Os rótulos vêm do app.
    editor.update(cx, |editor, cx| {
        let fields = InlineFields {
            chip: long_due,
            ..FIELDS
        };
        editor.set_inline_fields(Some(fields), cx);
        editor.set_today("2026-12-10", cx);
    });
    settle(cx);
    assert!(width(&editor, cx) > chip + px(40.));

    // Selecionar e clicar continuam caindo no lugar certo.
    keys(cx, "ctrl-a");
    set_cursor(&editor, cx, source.len());
    let at = position(&editor, cx, end + 1);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), end + 1);

    // Na linha da tarefa volta o texto cru.
    set_cursor(&editor, cx, field);
    let raw = width(&editor, cx);
    set_cursor(&editor, cx, source.len());
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    settle(cx);
    set_cursor(&editor, cx, field);
    assert!(position(&editor, cx, after).x > position(&editor, cx, field).x);
    assert!(raw > px(100.));
    assert_eq!(text(&editor, cx), source);
}

type Calls = Rc<RefCell<Vec<String>>>;

/// Um editor cujos resolvedores anotam cada chamada.
fn open_with_resources<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    embeds: &'static [(&'static str, &'static str)],
) -> (Editor, Calls, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let calls: Calls = Rc::default();
    let seen = calls.clone();
    let source = source.to_owned();
    let (editor, cx) = cx.add_window_view(move |window, cx| {
        let mut editor = MarkdownEditor::new(source, cx);
        let log = seen.clone();
        editor.set_embed_resolver(move |target| {
            log.borrow_mut().push(target.to_owned());
            embeds
                .iter()
                .find(|(name, _)| *name == target)
                .map(|(_, content)| (*content).to_owned())
        });
        let log = seen.clone();
        editor.set_image_resolver(move |target| {
            log.borrow_mut().push(target.to_owned());
            None
        });
        window.focus(&editor.focus_handle(cx), cx);
        editor
    });
    settle(cx);
    (editor, calls, cx)
}

#[gpui_kit::test]
fn resolvers_are_asked_once_per_target(cx: &mut TestAppContext) {
    let source =
        "inicio\n\n![[nota]]\n\n![[nota]]\n\n![x](a.png)\n\ntexto ![y](a.png)\n\n![[falta]]";
    let (editor, calls, cx) = open_with_resources(cx, source, &[("nota", "conteudo")]);
    let sorted = |calls: &Calls| {
        let mut calls = calls.borrow().clone();
        calls.sort();
        calls
    };
    type_text(cx, "abc");
    keys(cx, "down down ctrl-end ctrl-home");
    assert_eq!(sorted(&calls), ["a.png", "falta", "nota"]);

    editor.update(cx, |editor, cx| editor.invalidate_resources(cx));
    settle(cx);
    assert_eq!(calls.borrow().len(), 6);

    editor.update(cx, |editor, cx| editor.set_text("![[nota]]\n\nfim", cx));
    settle(cx);
    keys(cx, "ctrl-end");
    assert_eq!(calls.borrow().len(), 7);
    // Recarregar o mesmo texto também descarta o que estava guardado.
    editor.update(cx, |editor, cx| editor.set_text("![[nota]]\n\nfim", cx));
    settle(cx);
    assert_eq!(calls.borrow().len(), 8);
}

#[gpui_kit::test]
fn embeds_that_include_each_other_stop_at_depth_three(cx: &mut TestAppContext) {
    let embeds = &[
        ("a", "dentro de a\n\n![[b]]"),
        ("b", "dentro de b\n\n![[a]]"),
    ];
    let (editor, calls, cx) = open_with_resources(cx, "![[a]]\n\nfim", embeds);
    set_cursor(&editor, cx, "![[a]]\n\n".len());
    assert!(cx.debug_bounds("embed-3").is_some());
    assert!(cx.debug_bounds("embed-4").is_none());
    assert!(cx.debug_bounds("embed-limit").is_some());
    assert_eq!(*calls.borrow(), ["a", "b"]);
}
