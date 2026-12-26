use super::*;

const NOTE: &str = "# A\n\num\n\n# B\n\ndois\n";

fn fold_all(shell: &Shell, cx: &mut VisualTestContext) {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.update(cx, |editor, cx| editor.fold_all(cx));
    settle(cx);
}

fn folded(shell: &Shell, cx: &mut VisualTestContext) -> Vec<usize> {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| editor.folded_lines())
}

fn reopen_vault(shell: &Shell, cx: &mut VisualTestContext, dir: &TempDir) {
    on_shell(shell, cx, |shell, window, cx| shell.close_vault(window, cx));
    let path = dir.path().to_owned();
    on_shell(shell, cx, |shell, window, cx| {
        shell.open_external(&path, window, cx)
    });
}

#[gpui_kit::test]
fn folds_come_back_after_closing_the_note_and_restarting(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    fold_all(&shell, cx);
    assert_eq!(folded(&shell, cx), [0, 4]);

    keys(cx, "ctrl-w");
    open_note(&shell, cx, "a.md");
    assert_eq!(folded(&shell, cx), [0, 4]);

    reopen_vault(&shell, cx, &dir);
    assert_eq!(folded(&shell, cx), [0, 4]);
    let json: serde_json::Value =
        serde_json::from_str(&content(&dir, ".scriba/session.json")).unwrap();
    assert_eq!(json["folds"], serde_json::json!({"a.md": [0, 4]}));
    assert_eq!(content(&dir, "a.md"), NOTE);
}

#[gpui_kit::test]
fn a_line_that_stopped_being_a_heading_is_dropped(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    fold_all(&shell, cx);
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_vault(window, cx)
    });
    std::fs::write(dir.path().join("a.md"), "# A\n\num\n\nB\n\ndois\n").unwrap();
    let path = dir.path().to_owned();
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_external(&path, window, cx)
    });
    assert_eq!(folded(&shell, cx), [0]);
}

#[gpui_kit::test]
fn renaming_a_note_takes_its_folds(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    fold_all(&shell, cx);
    rename(&shell, cx, "a.md", "novo", false);
    keys(cx, "ctrl-w");
    open_note(&shell, cx, "novo.md");
    assert_eq!(folded(&shell, cx), [0, 4]);
}

#[gpui_kit::test]
fn an_adhoc_vault_writes_no_folds_to_disk(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_vault(window, cx)
    });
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
    fold_all(&shell, cx);
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_vault(window, cx)
    });
    assert!(!dir.path().join(".scriba").exists());
}

#[gpui_kit::test]
fn opening_a_fold_by_going_to_its_text_is_saved(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    fold_all(&shell, cx);
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let at = NOTE.find("dois").unwrap();
    editor.update(cx, |editor, cx| editor.scroll_to_offset(at, cx));
    settle(cx);
    assert_eq!(folded(&shell, cx), [0]);

    keys(cx, "ctrl-w");
    open_note(&shell, cx, "a.md");
    assert_eq!(folded(&shell, cx), [0]);
}
