use super::*;

#[gpui_kit::test]
fn views_read_and_change_notes_through_the_window(cx: &mut TestAppContext) {
    let dir = vault(&[("aberta.md", "- [ ] a\r\n"), ("fechada.md", "- [ ] f\r\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "aberta.md");
    type_text(cx, "x");
    let read = |cx: &mut VisualTestContext, path: &str| {
        shell.read_with(cx, |shell, cx| {
            shell.read_note(&vault_path(path), cx).unwrap()
        })
    };
    assert_eq!(read(cx, "aberta.md"), "x- [ ] a\r\n", "o que está na aba");

    for path in ["aberta.md", "fechada.md"] {
        on_shell(&shell, cx, |shell, window, cx| {
            shell
                .edit_note(
                    &vault_path(path),
                    |text| text.replace("[ ]", "[x]"),
                    window,
                    cx,
                )
                .unwrap();
        });
    }
    assert_eq!(content(&dir, "aberta.md"), "x- [x] a\r\n");
    assert_eq!(content(&dir, "fechada.md"), "- [x] f\r\n");
    assert_eq!(read(cx, "aberta.md"), "x- [x] a\r\n");
    assert_eq!(tabs(&shell, cx), ["aberta.md"], "nada é aberto");
}

#[gpui_kit::test]
fn images_and_embeds_created_later_appear(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "texto\n\n![[outra]]\n\n![[alta.svg]]\n\nfim\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    assert!(
        cx.debug_bounds("embed-1").is_none(),
        "a nota ainda não existe"
    );
    let before = top_of(&shell, cx, "fim");

    std::fs::write(dir.path().join("outra.md"), "# Chegou\n").unwrap();
    refresh(&shell, cx);
    assert!(cx.debug_bounds("embed-1").is_some(), "o embed apareceu");
    let with_embed = top_of(&shell, cx, "fim");

    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="300"><rect width="40" height="300" fill="#808080"/></svg>"##;
    std::fs::write(dir.path().join("alta.svg"), svg).unwrap();
    refresh(&shell, cx);
    // A imagem é lida em segundo plano.
    settle(cx);
    let with_image = top_of(&shell, cx, "fim");
    assert!(
        with_image - with_embed >= 200.,
        "a imagem apareceu: {before} {with_embed} {with_image}"
    );

    // Uma imagem alterada é lida de novo, não a que já estava decodificada.
    std::fs::write(dir.path().join("alta.svg"), svg.replace("300", "600")).unwrap();
    refresh(&shell, cx);
    settle(cx);
    let after_change = top_of(&shell, cx, "fim");
    assert!(
        after_change - with_image >= 200.,
        "a imagem alterada apareceu: {with_image} {after_change}"
    );
}

#[gpui_kit::test]
fn external_links_go_to_the_system_and_other_schemes_do_not(cx: &mut TestAppContext) {
    let dir = vault(&[(
        "a.md",
        "texto\n\n[arquivo](file:///etc/passwd)\n\n[site](https://example.com/pagina)\n",
    )]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");

    click_text(&shell, cx, "arquivo", Modifiers::none());
    assert_eq!(cx.opened_url(), None);
    click_text(&shell, cx, "site", Modifiers::none());
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/pagina")
    );
    assert_eq!(tabs(&shell, cx), ["a.md"]);
}

#[gpui_kit::test]
fn the_status_bar_says_while_the_vault_is_being_indexed(cx: &mut TestAppContext) {
    let first = vault(&[("a.md", "x\n")]);
    let second = vault(&[("b.md", "y\n")]);
    let (shell, cx) = open(cx, Settings::default(), first.path());
    assert!(cx.debug_bounds("status-indexing").is_none());

    let path = second.path().to_path_buf();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&path, window, cx));
    });
    // Desenha antes de o trabalho em segundo plano correr.
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("status-indexing").is_some());
    settle(cx);
    assert!(cx.debug_bounds("status-indexing").is_none());
}

#[gpui_kit::test]
fn reopening_a_view_tab_gives_it_the_focus_back(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let open_calendar = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_view(CALENDAR_VIEW, window, cx));
        });
        settle(cx);
        cx.update(|window, cx| window.focused(cx))
            .expect("algo em foco")
    };
    let view = open_calendar(cx);

    open_note(&shell, cx, "a.md");
    assert_ne!(
        cx.update(|window, cx| window.focused(cx)),
        Some(view.clone())
    );
    // A aba já existe: a vista não é construída de novo.
    assert_eq!(open_calendar(cx), view);
}

#[gpui_kit::test]
fn without_a_note_the_status_bar_counts_the_vault_notes(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\n"), ("b.md", "dois\n"), ("c.png", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    assert!(
        cx.debug_bounds("status-vault-notes-2").is_none(),
        "com nota"
    );

    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_view(CALENDAR_VIEW, window, cx));
    });
    settle(cx);
    assert!(cx.debug_bounds("status-bar").is_some(), "vista");
    assert!(cx.debug_bounds("status-vault-notes-2").is_some(), "vista");
}

#[gpui_kit::test]
fn tasks_and_the_time_report_say_their_own_thing_in_the_status_bar(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "- [ ] um\n- [ ] dois\n- [x] feita\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    wait(cx, 5);
    for (view, item) in [
        (TASKS_VIEW, "status-open-tasks-2"),
        (REPORT_VIEW, "status-time-log"),
    ] {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_view(view, window, cx));
        });
        settle(cx);
        assert!(cx.debug_bounds(item).is_some(), "{view}");
        assert!(cx.debug_bounds("status-vault-notes-1").is_none(), "{view}");
    }
}

#[gpui_kit::test]
fn the_plain_stopwatch_shows_in_the_status_bar(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\n")]);
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    let at = |cx: &mut VisualTestContext, time: &'static str| {
        cx.update(|_, cx| {
            host::set_clock(cx, move || time.parse().expect("uma data"));
        });
    };
    let toggle = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let timers = cx.global::<Services>().timers.clone();
            timers.update(cx, |timers, cx| timers.toggle_stopwatch(cx));
        });
        settle(cx);
    };
    assert!(cx.debug_bounds("status-stopwatch").is_none());

    at(cx, "2026-03-02T10:00:00-03:00[America/Sao_Paulo]");
    toggle(cx);
    assert!(cx.debug_bounds("status-stopwatch").is_some(), "correndo");
    at(cx, "2026-03-02T10:01:30-03:00[America/Sao_Paulo]");
    toggle(cx);
    assert!(cx.debug_bounds("status-stopwatch").is_some(), "pausado");

    cx.update(|_, cx| {
        let timers = cx.global::<Services>().timers.clone();
        timers.update(cx, |timers, cx| timers.reset_stopwatch(cx));
    });
    settle(cx);
    assert!(cx.debug_bounds("status-stopwatch").is_none(), "zerado");
}

fn set_zoom(cx: &mut VisualTestContext, zoom: f32) {
    cx.update(|_, cx| app::update_settings(cx, |settings| settings.appearance.zoom = zoom));
    settle(cx);
}

#[gpui_kit::test]
fn zoom_scales_the_editor_font(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let configured = cx.update(|_, cx| app::settings(cx).editor.font_size);
    set_zoom(cx, 1.5);
    let appearance = editor.read_with(cx, |editor, _| editor.appearance().clone());
    assert_eq!(appearance.font_size, gpui_kit::px(configured * 1.5));
}

#[gpui_kit::test]
fn the_status_bar_grows_with_zoom(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let height = |cx: &mut VisualTestContext| cx.debug_bounds("status-bar").unwrap().size.height;
    set_zoom(cx, 1.0);
    let normal = height(cx);
    set_zoom(cx, 2.0);
    assert_eq!(height(cx), normal * 2.0);
}

#[gpui_kit::test]
fn the_word_count_skips_comments(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um %%dois três%% quatro")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    assert!(cx.debug_bounds("status-words-2").is_some());
    // O tempo de leitura vem desligado.
    assert!(cx.debug_bounds("status-reading").is_none());
}

#[gpui_kit::test]
fn the_status_bar_counts_the_selection_and_the_reading_time(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um dois tres quatro\n")]);
    let (shell, cx) = open(cx, with_reading_time(), dir.path());
    open_note(&shell, cx, "a.md");
    assert!(cx.debug_bounds("status-words-4").is_some());
    assert!(cx.debug_bounds("status-reading").is_some());
    assert!(cx.debug_bounds("status-selection-3").is_none());

    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.select(0..12, cx)));
    settle(cx);
    assert!(cx.debug_bounds("status-selection-3").is_some());
    assert!(cx.debug_bounds("status-words-4").is_none());

    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.select(2..2, cx)));
    settle(cx);
    assert!(cx.debug_bounds("status-selection-3").is_none());
    assert!(cx.debug_bounds("status-words-4").is_some());
}

#[gpui_kit::test]
fn the_backlinks_count_opens_the_panel(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("a.md", "alvo\n"),
        ("b.md", "vai para [[a]]\n"),
        ("c.md", "tambem [[a]] e [[a]]\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    settle(cx);
    assert!(cx.debug_bounds("status-backlinks-3").is_none());
    let bounds = cx
        .debug_bounds("status-backlinks-2")
        .expect("two source notes");
    cx.simulate_click(bounds.center(), Modifiers::none());
    settle(cx);
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).open_right_view()),
        Some("backlinks")
    );
}

#[gpui_kit::test]
fn an_empty_note_shows_no_reading_time(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "\n")]);
    let (shell, cx) = open(cx, with_reading_time(), dir.path());
    open_note(&shell, cx, "a.md");
    assert!(cx.debug_bounds("status-reading").is_none());
}
