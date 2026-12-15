use super::*;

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
