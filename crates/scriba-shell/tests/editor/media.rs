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

type Drawn = Rc<RefCell<Vec<EmbedFile>>>;

/// Desenha os `.xyz` como uma caixa e devolve o que recebeu no último quadro.
fn draw_xyz(editor: &Editor, cx: &mut VisualTestContext) -> Drawn {
    let drawn: Drawn = Rc::default();
    let seen = drawn.clone();
    let renderer: EmbedRenderer = Rc::new(move |file, _, _| {
        seen.borrow_mut().push(file.clone());
        div()
            .debug_selector(|| "xyz".to_owned())
            .w(px(40.))
            .h(px(20.))
            .into_any_element()
    });
    editor.update(cx, |editor, cx| {
        editor.set_file_resolver(|target, _| {
            VaultPath::new(target)
                .ok()
                .filter(|_| !target.starts_with("falta"))
        });
        editor.set_embed_renderer("XYZ", renderer);
        cx.notify();
    });
    settle(cx);
    drawn
}

fn last(drawn: &Drawn) -> EmbedFile {
    let found = drawn.borrow().last().cloned();
    found.expect("o renderizador não foi chamado")
}

/// O que chega a quem desenha `target`, cuja linha acaba em `ends`.
fn file(target: &str, label: &str, ends: Option<usize>) -> EmbedFile {
    EmbedFile {
        path: VaultPath::new(target).ok(),
        target: target.to_owned(),
        label: label.to_owned(),
        interactive: true,
        ends,
    }
}

#[gpui_kit::test]
fn a_registered_extension_draws_the_file_in_live_and_reading(cx: &mut TestAppContext) {
    let (editor, calls, cx) = open_with_resources(cx, "![[a.xyz]]\n\nfim", &[]);
    set_cursor(&editor, cx, "![[a.xyz]]\n\n".len());
    // Sem registro, é um embed como os outros: o app é perguntado pela nota.
    assert_eq!(*calls.borrow(), ["a.xyz"]);
    assert!(cx.debug_bounds("xyz").is_none());

    let drawn = draw_xyz(&editor, cx);
    assert_eq!(last(&drawn), file("a.xyz", "", Some("![[a.xyz]]".len())));
    drawn.borrow_mut().clear();
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert_eq!(last(&drawn), file("a.xyz", "", None));

    editor.update(cx, |editor, cx| {
        editor.clear_renderers();
        cx.notify();
    });
    drawn.borrow_mut().clear();
    settle(cx);
    assert!(drawn.borrow().is_empty());
}

#[gpui_kit::test]
fn a_drawn_file_gets_its_label_and_decoded_path(cx: &mut TestAppContext) {
    let source = "![[pasta/meu%20som.XYZ|rótulo]]\n\nfim";
    let (editor, _, cx) = open_with_resources(cx, source, &[]);
    set_cursor(&editor, cx, source.len());
    let drawn = draw_xyz(&editor, cx);
    assert_eq!(
        last(&drawn),
        file(
            "pasta/meu som.XYZ",
            "rótulo",
            Some(source.len() - "\n\nfim".len())
        )
    );

    editor.update(cx, |editor, cx| {
        editor.set_text("![[falta.xyz]]\n\nfim", cx)
    });
    set_cursor(&editor, cx, "![[falta.xyz]]\n\n".len());
    assert_eq!(last(&drawn).path, None);
    // Sem `|`, não há rótulo, mesmo com o alvo escrito com `%20`.
    assert_eq!(last(&drawn).label, "");

    editor.update(cx, |editor, cx| {
        editor.set_text("![[a%20b.xyz]]\n\nfim", cx)
    });
    set_cursor(&editor, cx, "![[a%20b.xyz]]\n\n".len());
    assert_eq!(
        last(&drawn),
        file("a b.xyz", "", Some("![[a%20b.xyz]]".len()))
    );
}

#[gpui_kit::test]
fn a_fragment_does_not_change_who_draws_the_file(cx: &mut TestAppContext) {
    let source = "![[a.xyz#^frame=1|rótulo]]\n\nfim";
    let (editor, _, cx) = open_with_resources(cx, source, &[]);
    set_cursor(&editor, cx, source.len());
    let drawn = draw_xyz(&editor, cx);
    let expected = EmbedFile {
        path: VaultPath::new("a.xyz").ok(),
        ..file(
            "a.xyz#^frame=1",
            "rótulo",
            Some(source.len() - "\n\nfim".len()),
        )
    };
    assert_eq!(last(&drawn), expected);
}

#[gpui_kit::test]
fn between_two_extensions_that_serve_the_longer_one_draws(cx: &mut TestAppContext) {
    let source = "![[a.abc.xyz]]\n\n![[b.xyz]]\n\nfim";
    let (editor, _, cx) = open_with_resources(cx, source, &[]);
    set_cursor(&editor, cx, source.len());
    let short = draw_xyz(&editor, cx);
    let long: Drawn = Rc::default();
    let seen = long.clone();
    editor.update(cx, |editor, cx| {
        let renderer: EmbedRenderer = Rc::new(move |file, _, _| {
            seen.borrow_mut().push(file.clone());
            div().into_any_element()
        });
        editor.set_embed_renderer("abc.xyz", renderer);
        short.borrow_mut().clear();
        cx.notify();
    });
    settle(cx);
    let targets = |drawn: &Drawn| {
        let mut all: Vec<String> = drawn.borrow().iter().map(|f| f.target.clone()).collect();
        all.sort();
        all.dedup();
        all
    };
    let ends = |drawn: &Drawn| last(drawn).ends;
    assert_eq!(ends(&long), Some("![[a.abc.xyz]]".len()));
    assert_eq!(ends(&short), Some("![[a.abc.xyz]]\n\n![[b.xyz]]".len()));
    assert_eq!(targets(&long), ["a.abc.xyz"]);
    assert_eq!(targets(&short), ["b.xyz"]);
}

#[gpui_kit::test]
fn a_file_inside_an_embedded_note_is_not_interactive(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_with_resources(cx, "![[nota]]\n\nfim", &[("nota", "![[a.xyz]]")]);
    set_cursor(&editor, cx, "![[nota]]\n\n".len());
    let drawn = draw_xyz(&editor, cx);
    let inside = EmbedFile {
        interactive: false,
        ..file("a.xyz", "", None)
    };
    assert_eq!(last(&drawn), inside);
}

#[gpui_kit::test]
fn clicking_beside_a_drawn_file_reveals_its_line(cx: &mut TestAppContext) {
    let source = "![[a.xyz]]\n\nfim";
    let (editor, _, cx) = open_with_resources(cx, source, &[]);
    set_cursor(&editor, cx, source.len());
    draw_xyz(&editor, cx);
    let drawn = cx.debug_bounds("xyz").expect("caixa desenhada");
    click(cx, point(drawn.right() + px(60.), drawn.center().y));
    assert!(cursor(&editor, cx) <= "![[a.xyz]]".len());
    assert!(cx.debug_bounds("xyz").is_none());
}
