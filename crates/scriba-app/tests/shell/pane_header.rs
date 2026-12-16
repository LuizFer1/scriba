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
