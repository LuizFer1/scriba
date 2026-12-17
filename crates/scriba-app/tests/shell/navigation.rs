use super::*;
use gpui_kit::{MouseButton, MouseDownEvent, NavigationDirection};

fn go_back(cx: &mut VisualTestContext) {
    keys(cx, "alt-left");
}

fn cursor(shell: &Shell, cx: &mut VisualTestContext) -> usize {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| editor.cursor())
}

fn follow(shell: &Shell, cx: &mut VisualTestContext, needle: &str) {
    click_text(shell, cx, needle, Modifiers::default());
}

fn chain() -> TempDir {
    vault(&[
        ("a.md", "# A\n\nir para [[b]]\n"),
        ("b.md", "# B\n\nir para [[c]]\n"),
        ("c.md", "# C\n\nir para [[d]]\n"),
        ("d.md", "# D\n"),
    ])
}

#[gpui_kit::test]
fn three_links_back_three_times_returns_note_and_cursor(cx: &mut TestAppContext) {
    let dir = chain();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.reveal_in_active(3..3, window, cx)
    });
    for needle in ["b]]", "c]]", "d]]"] {
        follow(&shell, cx, needle);
    }
    assert_eq!(active(&shell, cx).as_deref(), Some("d.md"));
    for expected in ["c.md", "b.md", "a.md"] {
        go_back(cx);
        assert_eq!(active(&shell, cx).as_deref(), Some(expected));
    }
    assert_eq!(cursor(&shell, cx), 3);
    keys(cx, "alt-right");
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
}

#[gpui_kit::test]
fn opening_from_the_middle_drops_forward(cx: &mut TestAppContext) {
    let dir = chain();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    follow(&shell, cx, "b]]");
    follow(&shell, cx, "c]]");
    go_back(cx);
    go_back(cx);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_at(&vault_path("d.md"), None, window, cx)
    });
    keys(cx, "alt-right");
    assert_eq!(active(&shell, cx).as_deref(), Some("d.md"));
    go_back(cx);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
}

#[gpui_kit::test]
fn switching_tabs_is_not_history(cx: &mut TestAppContext) {
    let dir = chain();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    open_note(&shell, cx, "b.md");
    open_note(&shell, cx, "a.md");
    go_back(cx);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
    assert_eq!(tabs(&shell, cx), ["a.md", "b.md"]);
}

#[gpui_kit::test]
fn a_deleted_note_is_skipped_by_back(cx: &mut TestAppContext) {
    let dir = chain();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    follow(&shell, cx, "b]]");
    follow(&shell, cx, "c]]");
    std::fs::remove_file(dir.path().join("b.md")).unwrap();
    go_back(cx);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
}

#[gpui_kit::test]
fn reopening_the_vault_brings_the_history_back(cx: &mut TestAppContext) {
    let dir = chain();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    follow(&shell, cx, "b]]");
    follow(&shell, cx, "c]]");
    go_back(cx);
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_vault(window, cx)
    });
    assert!(content(&dir, ".scriba/session.json").contains("history"));
    let path = dir.path().to_owned();
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_external(&path, window, cx)
    });
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    go_back(cx);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
    keys(cx, "alt-right");
    keys(cx, "alt-right");
    assert_eq!(active(&shell, cx).as_deref(), Some("c.md"));
}

#[gpui_kit::test]
fn an_adhoc_vault_keeps_no_history_on_disk(cx: &mut TestAppContext) {
    let dir = chain();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_vault(window, cx);
    });
    // `open` abre como vault normal; só o avulso a seguir é o que se mede.
    let _ = std::fs::remove_dir_all(dir.path().join(".scriba"));
    on_shell(&shell, cx, |shell, window, cx| {
        shell.switch_vault(
            dir.path().to_owned(),
            VaultMode::Standalone,
            None,
            window,
            cx,
        );
    });
    settle(cx);
    open_note(&shell, cx, "a.md");
    follow(&shell, cx, "b]]");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_vault(window, cx)
    });
    assert!(!dir.path().join(".scriba").exists());
}

#[gpui_kit::test]
fn mouse_back_button_goes_back(cx: &mut TestAppContext) {
    let dir = chain();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    follow(&shell, cx, "b]]");
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    for (button, expected) in [
        (NavigationDirection::Back, "a.md"),
        (NavigationDirection::Forward, "b.md"),
    ] {
        cx.simulate_event(MouseDownEvent {
            position: gpui_kit::point(gpui_kit::px(300.), gpui_kit::px(300.)),
            button: MouseButton::Navigate(button),
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        });
        settle(cx);
        assert_eq!(active(&shell, cx).as_deref(), Some(expected));
    }
}

#[gpui_kit::test]
fn a_link_to_a_title_inside_a_fold_shows_it(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("a.md", "# A\n\nir para [[b#Dentro]]\n"),
        ("b.md", "# B\n\n## Seção\n\n### Dentro\n\ntexto fundo\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "b.md");
    let arrow = cx.debug_bounds("fold-2").expect("seta de dobra");
    cx.simulate_click(arrow.center(), Modifiers::default());
    settle(cx);
    open_note(&shell, cx, "a.md");
    follow(&shell, cx, "b#Dentro");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let shown = editor.read_with(cx, |editor, _| editor.displayed_texts());
    assert!(shown.iter().any(|text| text == "texto fundo"), "{shown:?}");
}

#[gpui_kit::test]
fn navigating_inside_a_tab_keeps_its_mode(cx: &mut TestAppContext) {
    let dir = chain();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Reading, window, cx)
    });
    follow(&shell, cx, "b]]");
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).mode(cx)),
        NoteMode::Reading
    );
    go_back(cx);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).mode(cx)),
        NoteMode::Reading
    );
}
