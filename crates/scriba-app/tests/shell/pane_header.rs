use super::*;

fn roteiro() -> TempDir {
    vault(&[("Projetos/Roteiro v0.7.md", "# R\n"), ("a.md", "a")])
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn the_header_shows_the_folders_and_the_stem(cx: &mut TestAppContext) {
    let dir = roteiro();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Projetos/Roteiro v0.7.md");
    assert!(cx.debug_bounds("pane-header").is_some());
    assert!(cx.debug_bounds("header-crumb-Projetos").is_some());
    assert!(cx.debug_bounds("header-crumb-Roteiro v0.7").is_some());
}

#[gpui_kit::test]
fn clicking_a_folder_reveals_it_in_the_files_view(cx: &mut TestAppContext) {
    let dir = roteiro();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Projetos/Roteiro v0.7.md");
    on_shell(&shell, cx, |w, window, cx| {
        w.open_view("search", window, cx)
    });
    click(cx, "header-crumb-Projetos");
    let expanded = shell.read_with(cx, |shell, cx| {
        shell
            .vault()
            .read(cx)
            .expanded
            .contains(&vault_path("Projetos"))
    });
    assert!(expanded);
    assert_eq!(shell.read_with(cx, |shell, _| shell.left_view()), "files");
}

#[gpui_kit::test]
fn the_back_button_returns_to_the_previous_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "# A\n\nir para [[b]]\n"), ("b.md", "# B\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    on_shell(&shell, cx, |w, window, cx| {
        w.reveal_in_active(3..3, window, cx)
    });
    click_text(&shell, cx, "b]]", Modifiers::default());
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    click(cx, "header-back");
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
}

#[gpui_kit::test]
fn the_mode_button_switches_the_mode(cx: &mut TestAppContext) {
    let dir = roteiro();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    click(cx, "header-mode-reading");
    assert_eq!(
        shell.read_with(cx, |shell, cx| shell.mode(cx)),
        NoteMode::Reading
    );
}

#[gpui_kit::test]
fn the_status_bar_has_no_mode_buttons(cx: &mut TestAppContext) {
    let dir = roteiro();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let bar = cx.debug_bounds("status-bar").unwrap();
    let mode = cx.debug_bounds("header-mode-live").unwrap();
    assert!(!bar.contains(&mode.center()));
}

#[gpui_kit::test]
fn a_view_tab_has_no_header(cx: &mut TestAppContext) {
    let dir = roteiro();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    on_shell(&shell, cx, |w, window, cx| {
        w.open_view("settings", window, cx)
    });
    assert!(cx.debug_bounds("pane-header").is_none());
}

#[gpui_kit::test]
fn copy_path_puts_the_vault_relative_path_on_the_clipboard(cx: &mut TestAppContext) {
    let dir = roteiro();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Projetos/Roteiro v0.7.md");
    run_from_palette(cx, "cmd.note_copy_path");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("Projetos/Roteiro v0.7.md"));
}

#[gpui_kit::test]
fn move_by_the_palette_moves_the_note_and_updates_links(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("Projetos/Roteiro.md", "# R\n"),
        ("Arquivo/x.md", "x"),
        ("b.md", "veja [[Projetos/Roteiro]]\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Projetos/Roteiro.md");
    run_from_palette(cx, "cmd.note_move");
    type_text(cx, "Arquivo");
    keys(cx, "enter");
    settle(cx);
    assert!(dir.path().join("Arquivo/Roteiro.md").is_file());
    assert!(!dir.path().join("Projetos/Roteiro.md").exists());
    assert!(content(&dir, "b.md").contains("[[Arquivo/Roteiro]]"));
}

#[gpui_kit::test]
fn jumping_two_entries_opens_the_right_note(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("a.md", "# A\n\n[[b]]\n"),
        ("b.md", "# B\n\n[[c]]\n"),
        ("c.md", "# C\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    for needle in ["b]]", "c]]"] {
        on_shell(&shell, cx, |w, window, cx| {
            w.reveal_in_active(3..3, window, cx)
        });
        click_text(&shell, cx, needle, Modifiers::default());
    }
    assert_eq!(active(&shell, cx).as_deref(), Some("c.md"));
    on_shell(&shell, cx, |w, window, cx| w.nav_jump(0, window, cx));
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
}

/// O menu ⋯ com tudo ligado.
fn menu(cx: &mut TestAppContext) -> Vec<(&'static str, &'static str)> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, pt_br_settings(), None);
        scriba_app::workspace::pane_header::note_menu(cx)
    })
}

#[gpui_kit::test]
fn the_more_menu_has_the_export_item(cx: &mut TestAppContext) {
    let menu = menu(cx);
    let item = menu.iter().find(|(id, _)| *id == "note.export_html");
    let (_, title) = item.expect("export item");
    assert_eq!(*title, "cmd.note_export_html");
}

#[gpui_kit::test]
fn the_more_menu_keeps_its_order(cx: &mut TestAppContext) {
    let ids: Vec<&str> = menu(cx).into_iter().map(|(id, _)| id).collect();
    assert_eq!(
        ids,
        [
            "note.rename",
            "note.move",
            "note.favorite",
            "note.reveal",
            "note.copy_path",
            "note.export_html",
            "note.export_pdf",
        ]
    );
}

#[gpui_kit::test]
fn the_empty_workspace_actions_keep_their_order(cx: &mut TestAppContext) {
    let dir = vault(&[("Ideias.md", "")]);
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    let tops = ["empty-new", "empty-open", "empty-daily", "empty-palette"]
        .map(|row| cx.debug_bounds(row).unwrap().origin.y);
    assert!(tops.is_sorted_by(|above, below| above < below), "{tops:?}");
}

#[gpui_kit::test]
fn the_empty_workspace_daily_action_opens_the_daily_note(cx: &mut TestAppContext) {
    let dir = vault(&[("Ideias.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    assert_eq!(active(&shell, cx), None);
    click(cx, "empty-daily");
    assert!(active(&shell, cx).is_some());
}
