use scriba_app::views::daily;

use super::*;

#[gpui_kit::test]
fn a_session_kept_in_the_settings_moves_into_the_vault(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let mut settings = Settings::default();
    settings.sessions.insert(
        dir.path().display().to_string(),
        VaultSession {
            panes: vec![PaneSession {
                tabs: vec!["a.md".into()],
                active: 0,
                ..PaneSession::default()
            }],
            ..VaultSession::default()
        },
    );
    let (shell, cx) = open(cx, settings, dir.path());
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    assert!(content(&dir, ".scriba/session.json").contains("a.md"));
    cx.update(|_, cx| assert!(app::settings(cx).sessions.is_empty()));
}

#[gpui_kit::test]
fn favorites_are_kept_in_the_vault_and_follow_renames(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    on_shell(&shell, cx, |shell, _, cx| shell.toggle_active_favorite(cx));
    assert!(content(&dir, ".scriba/favorites.json").contains("a.md"));
    assert!(
        cx.debug_bounds("favorite-a.md").is_some(),
        "na barra lateral"
    );

    rename(&shell, cx, "a.md", "z", false);
    assert!(content(&dir, ".scriba/favorites.json").contains("z.md"));
    assert!(cx.debug_bounds("favorite-z.md").is_some());

    on_shell(&shell, cx, |shell, _, cx| {
        shell.toggle_favorite(&vault_path("z.md"), cx)
    });
    assert!(cx.debug_bounds("favorite-z.md").is_none());
    assert!(!content(&dir, ".scriba/favorites.json").contains("z.md"));
}

#[gpui_kit::test]
fn the_daily_note_comes_from_its_template(cx: &mut TestAppContext) {
    // Um formato sem datas deixa o nome fixo.
    let dir = vault(&[
        (
            ".scriba/config.json",
            r#"{"daily_folder":"Diario","daily_format":"Hoje","daily_template":"Templates/dia.md"}"#,
        ),
        ("Templates/dia.md", "# {{title}}\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-shift-d");
    assert_eq!(active(&shell, cx).as_deref(), Some("Diario/Hoje.md"));
    assert_eq!(content(&dir, "Diario/Hoje.md"), "# Hoje\n");

    // De novo só abre: nada é reescrito.
    type_text(cx, "x");
    wait(cx, 2);
    let written = content(&dir, "Diario/Hoje.md");
    keys(cx, "ctrl-shift-d");
    assert_eq!(content(&dir, "Diario/Hoje.md"), written);
    assert_eq!(tabs(&shell, cx), ["Diario/Hoje.md"]);
}

#[gpui_kit::test]
fn a_template_is_inserted_with_the_line_endings_of_the_note(cx: &mut TestAppContext) {
    let dir = vault(&[("Templates/m.md", "de {{title}}\n"), ("nota.md", "fim\r\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "nota.md");
    on_shell(&shell, cx, |shell, window, cx| {
        daily::insert_template(shell, &vault_path("Templates/m.md"), window, cx)
    });
    wait(cx, 2);
    assert_eq!(content(&dir, "nota.md"), "de nota\r\nfim\r\n");
}

#[gpui_kit::test]
fn a_template_with_cursor_leaves_the_caret_there(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("Templates/m.md", "a\n{{cursor}}b\n"),
        ("lf.md", "x\n"),
        ("crlf.md", "x\r\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    for (note, expected) in [("lf.md", "a\n|b\nx\n"), ("crlf.md", "a\r\n|b\r\nx\r\n")] {
        open_note(&shell, cx, note);
        let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
        editor.update(cx, |editor, cx| editor.select(0..0, cx));
        on_shell(&shell, cx, |shell, window, cx| {
            daily::insert_template(shell, &vault_path("Templates/m.md"), window, cx)
        });
        editor.read_with(cx, |editor, _| {
            let caret = editor.selection().start;
            let mut text = editor.text().to_string();
            text.insert(caret, '|');
            assert_eq!(text, expected);
        });
    }
}

#[gpui_kit::test]
fn the_daily_note_starts_at_the_cursor_variable(cx: &mut TestAppContext) {
    let dir = vault(&[
        (
            ".scriba/config.json",
            r#"{"daily_folder":"Diario","daily_format":"Hoje","daily_template":"Templates/dia.md"}"#,
        ),
        ("Templates/dia.md", "# {{title}}\n\n{{cursor}}fim\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-shift-d");
    assert_eq!(content(&dir, "Diario/Hoje.md"), "# Hoje\n\nfim\n");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| assert_eq!(editor.selection(), 8..8));
}

#[gpui_kit::test]
fn the_quick_switcher_creates_a_note_that_does_not_exist(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_quick_open(window, cx)
    });
    type_text(cx, "Ideia");
    keys(cx, "enter");
    assert!(dir.path().join("Ideia.md").is_file());
    assert_eq!(active(&shell, cx).as_deref(), Some("Ideia.md"));
}

#[gpui_kit::test]
fn the_search_view_opens_the_first_result(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "nada\n"), ("b.md", "um\n\numa agulha aqui\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-shift-f");
    type_text(cx, "agulha");
    wait(cx, 1);
    keys(cx, "enter");
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| {
        assert_eq!(&editor.text()[editor.selection()], "agulha");
    });
}

#[gpui_kit::test]
fn the_note_panels_render_with_content(cx: &mut TestAppContext) {
    let dir = vault(&[
        (
            "a.md",
            "---\ntags: [x/y]\n---\n# Um\n## Dois\n\n[[b]] [[falta]]\n",
        ),
        ("b.md", "[[a]] #x\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    for view in ["backlinks", "outline", "tags", "search"] {
        on_shell(&shell, cx, |shell, window, cx| {
            shell.open_view(view, window, cx)
        });
    }
}

#[gpui_kit::test]
fn changed_shortcuts_apply_without_restarting(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    cx.update(|_, cx| {
        app::update_settings(cx, |s| {
            s.keybindings.insert("tab.close".into(), "ctrl-k".into());
        });
        rebind(cx);
    });
    keys(cx, "ctrl-w");
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    keys(cx, "ctrl-k");
    assert!(tabs(&shell, cx).is_empty());

    cx.update(|_, cx| {
        app::update_settings(cx, |s| s.keybindings.clear());
        rebind(cx);
    });
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-k");
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    keys(cx, "ctrl-w");
    assert!(tabs(&shell, cx).is_empty());
}

#[gpui_kit::test]
#[ignore = "manda arquivos para a lixeira do sistema"]
fn deleting_open_notes_and_folders_closes_their_tabs(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("scriba-teste-nota.md", ""),
        ("scriba-teste-pasta/x.md", ""),
        ("scriba-teste-pasta/y.md", ""),
        ("fica.md", ""),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    for note in [
        "fica.md",
        "scriba-teste-pasta/x.md",
        "scriba-teste-pasta/y.md",
        "scriba-teste-nota.md",
    ] {
        open_note(&shell, cx, note);
    }
    on_shell(&shell, cx, |shell, _, cx| {
        shell.toggle_favorite(&vault_path("scriba-teste-pasta/x.md"), cx)
    });
    // Apagar a nota logo depois de digitar: o salvamento pendente não a recria.
    type_text(cx, "texto");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.confirm_delete(vault_path("scriba-teste-nota.md"), false, window, cx)
    });
    keys(cx, "enter");
    wait(cx, 2);
    assert!(!dir.path().join("scriba-teste-nota.md").exists());
    assert_eq!(tabs(&shell, cx).len(), 3);

    on_shell(&shell, cx, |shell, window, cx| {
        shell.confirm_delete(vault_path("scriba-teste-pasta"), true, window, cx)
    });
    keys(cx, "enter");
    wait(cx, 2);
    assert!(!dir.path().join("scriba-teste-pasta").exists());
    assert_eq!(tabs(&shell, cx), ["fica.md"]);
    assert!(!content(&dir, ".scriba/favorites.json").contains("x.md"));
    let known = shell.read_with(cx, |shell, cx| {
        shell.index().read(cx).data().files().count()
    });
    assert_eq!(known, 1);
}

#[gpui_kit::test]
fn formatting_commands_reach_the_active_editor(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "palavra\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.select(0..7, cx)));
    keys(cx, "ctrl-i");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "*palavra*\n");
}

#[gpui_kit::test]
fn shortcuts_survive_the_focused_view_going_away(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-shift-f");
    // O campo de busca, que tinha o foco, sai da tela.
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("tags", window, cx)
    });
    keys(cx, "ctrl-w");
    assert!(tabs(&shell, cx).is_empty());
}

#[gpui_kit::test]
fn editor_shortcuts_apply_only_inside_the_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "palavra\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.select(0..7, cx)));
    keys(cx, "ctrl-b");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "**palavra**\n");

    // Ctrl+F abre a busca da nota e Esc a fecha.
    assert!(!find_open(&shell, cx));
    keys(cx, "ctrl-f");
    assert!(find_open(&shell, cx));
    keys(cx, "escape");
    assert!(!find_open(&shell, cx));
    keys(cx, "ctrl-h");
    assert!(find_open(&shell, cx));
    keys(cx, "escape");
    assert!(!find_open(&shell, cx));
}

#[gpui_kit::test]
fn the_find_shortcut_can_be_moved_like_any_other(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "palavra\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    cx.update(|_, cx| {
        app::update_settings(cx, |s| {
            s.keybindings
                .insert("editor.find".into(), "ctrl-alt-f".into());
        });
        rebind(cx);
    });
    keys(cx, "ctrl-f");
    assert!(
        !find_open(&shell, cx),
        "o atalho antigo do editor sai junto"
    );
    keys(cx, "ctrl-alt-f");
    assert!(find_open(&shell, cx));
}

/// a.md < c.md < b.md em data de modificação.
fn saved_modified_dates(dir: &tempfile::TempDir) {
    for (name, secs) in [("a.md", 1_000), ("b.md", 3_000), ("c.md", 2_000)] {
        let file = std::fs::File::options()
            .write(true)
            .open(dir.path().join(name))
            .unwrap();
        file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }
}

#[gpui_kit::test]
fn a_vault_opens_with_the_saved_tree_sort(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", ""), ("c.md", ""), ("pasta/x.md", "")]);
    saved_modified_dates(&dir);
    std::fs::create_dir(dir.path().join(".scriba")).unwrap();
    std::fs::write(
        dir.path().join(".scriba/config.json"),
        r#"{"tree_sort":"modified"}"#,
    )
    .unwrap();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let order: Vec<String> = cx.update(|_, cx| {
        let model = shell.read(cx).vault().read(cx);
        model.tree.iter().map(|n| n.path.to_string()).collect()
    });
    assert_eq!(order, ["pasta", "b.md", "c.md", "a.md"]);
}

#[gpui_kit::test]
fn the_tree_reorders_when_tree_sort_changes(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", ""), ("c.md", ""), ("pasta/x.md", "")]);
    saved_modified_dates(&dir);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let order = |cx: &mut VisualTestContext| -> Vec<String> {
        cx.update(|_, cx| {
            let model = shell.read(cx).vault().read(cx);
            model
                .tree
                .iter()
                .map(|node| node.path.to_string())
                .collect()
        })
    };
    assert_eq!(order(cx), ["pasta", "a.md", "b.md", "c.md"]);

    let store = cx.update(|_, cx| shell.read(cx).store().clone());
    cx.update(|_, cx| {
        store.update(cx, |store, cx| {
            store.update_config(|config| config.tree_sort = TreeSort::Modified, cx)
        })
    });
    settle(cx);
    assert_eq!(order(cx), ["pasta", "b.md", "c.md", "a.md"]);
}

#[gpui_kit::test]
fn the_sidebars_come_back_when_the_vault_reopens(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    on_shell(&shell, cx, |shell, window, cx| {
        shell.toggle_sidebar(cx);
        shell.open_view("outline", window, cx);
        shell.close_vault(window, cx);
        // Muda o estado em memória sem vault (nada é gravado), para que só a
        // sessão do disco possa devolvê-lo.
        shell.toggle_sidebar(cx);
        shell.toggle_right_sidebar(cx);
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(shell.left_open());
        assert_eq!(shell.open_right_view(), None);
    });
    let path = dir.path().to_owned();
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_external(&path, window, cx)
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(!shell.left_open());
        assert_eq!(shell.open_right_view(), Some("outline"));
    });
}

#[gpui_kit::test]
fn a_session_with_bad_sidebar_views_falls_back(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    std::fs::create_dir(dir.path().join(".scriba")).unwrap();
    std::fs::write(
        dir.path().join(".scriba/session.json"),
        r#"{"left_view":"nope","right_view":"search","right_open":true}"#,
    )
    .unwrap();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert_eq!(shell.left_view(), "files");
        // Aberto, o painel volta aberto, mas com a primeira vista dele.
        assert_eq!(shell.open_right_view(), Some("outline"));
    });
}

#[gpui_kit::test]
fn a_right_panel_opened_from_the_title_bar_comes_back(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let path = dir.path().to_owned();
    on_shell(&shell, cx, |shell, window, cx| {
        if shell.right_open() {
            shell.toggle_right_sidebar(cx);
        }
        shell.toggle_right_sidebar(cx);
        shell.close_vault(window, cx);
        shell.open_external(&path, window, cx);
    });
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).open_right_view()),
        Some("outline")
    );
}
