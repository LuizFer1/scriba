//! A aba da diferença e o desfazer.

use super::*;

/// Aceita o diálogo aberto.
fn accept(cx: &mut VisualTestContext) {
    keys(cx, "enter");
    settle(cx);
}

fn active(shell: &Shell, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| shell.read(cx).active_text().map(str::to_owned))
}

#[gpui_kit::test]
fn the_skipped_lines_fill_the_width(cx: &mut TestAppContext) {
    let same = "igual\n".repeat(20);
    let rig = rig(cx, &[("a.md", &format!("um\n{same}dois\n"))]);
    let cx = rig.cx;
    let text = format!("1\n{same}2\n");
    write(&rig.root.path().join("a"), "a.md", &text);
    run_from_palette(cx, "cmd.git_panel");

    click(cx, "git-row-0");

    let mut width = |id| cx.debug_bounds(id).unwrap().size.width;
    assert_eq!(width("git-diff-equal"), width("git-diff-line-0"));
}

/// Abre o painel, escolhe a primeira linha e pede para desfazer.
fn undo_first_row(cx: &mut VisualTestContext) {
    run_from_palette(cx, "cmd.git_panel");
    keys(cx, "down");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    click(cx, "git-row-undo");
}

fn changes(cx: &mut VisualTestContext) -> usize {
    pending(cx).0
}

#[gpui_kit::test]
fn an_edited_row_opens_the_difference_and_follows_the_note(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\ndois\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    write(&vault, "a.md", "um\ntrês\n");
    run_from_palette(cx, "cmd.git_panel");

    click(cx, "git-row-0");

    assert!(shown(cx, "git-diff"));
    assert!(shown(cx, "git-diff-line-2"));
    assert!(!shown(cx, "git-diff-line-3"));

    // Copia o texto das linhas escolhidas.
    click(cx, "git-diff-line-1");
    keys(cx, "shift-down ctrl-c");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("dois\ntrês"));

    write(&vault, "a.md", "um\ntrês\nquatro\n");
    run_from_palette(cx, "cmd.git_panel");
    assert!(shown(cx, "git-diff-line-3"));

    click(cx, "git-diff-line-2");
    click(cx, "git-diff-open");
    assert_eq!(active(&shell, cx).as_deref(), Some("um\ntrês\nquatro\n"));
    let cursor = cx.update(|_, cx| {
        let editor = shell.read(cx).active_editor(cx).unwrap();
        editor.read(cx).cursor()
    });
    // A terceira linha do diff é a segunda da nota.
    assert_eq!(cursor, "um\n".len());
}

#[gpui_kit::test]
fn the_command_opens_the_difference_ready_for_the_keyboard(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    write(&rig.root.path().join("a"), "a.md", "dois\n");
    open_note(&shell, cx, "a.md");

    run_from_palette(cx, "cmd.git_diff");
    keys(cx, "ctrl-a ctrl-c");

    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("um\ndois"));
}

#[gpui_kit::test]
fn undoing_an_edit_keeps_the_unsaved_text_one_ctrl_z_away(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    write(&vault, "a.md", "dois\n");
    open_note(&shell, cx, "a.md");
    keys(cx, "x");
    let typed = active(&shell, cx).unwrap();
    assert_ne!(typed, "dois\n");

    undo_first_row(cx);
    accept(cx);

    assert_eq!(active(&shell, cx).as_deref(), Some("um\n"));
    assert_eq!(fs::read_to_string(vault.join("a.md")).unwrap(), "um\n");

    keys(cx, "ctrl-z");
    assert_eq!(active(&shell, cx).as_deref(), Some(typed.as_str()));
}

#[gpui_kit::test]
fn undoing_a_new_note_sends_it_to_the_trash(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    write(&vault, "nova.md", "daqui\n");

    undo_first_row(cx);
    accept(cx);

    assert!(!vault.join("nova.md").exists());
    run_from_palette(cx, "cmd.git_panel");
    assert_eq!(changes(cx), 0);
}

#[gpui_kit::test]
fn undoing_a_deleted_note_brings_it_back(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("pasta/a.md", "um\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    fs::remove_dir_all(vault.join("pasta")).unwrap();

    undo_first_row(cx);
    accept(cx);

    assert_eq!(
        fs::read_to_string(vault.join("pasta/a.md")).unwrap(),
        "um\n"
    );
}

#[gpui_kit::test]
fn undoing_gives_back_the_line_endings_of_the_commit(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\r\ndois\r\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    write(&vault, "a.md", "um\ntrês\n");

    undo_first_row(cx);
    accept(cx);

    assert_eq!(
        fs::read_to_string(vault.join("a.md")).unwrap(),
        "um\r\ndois\r\n"
    );
    keys(cx, "ctrl-z");
    assert_eq!(active(&shell, cx).as_deref(), Some("um\ntrês\n"));
}

#[gpui_kit::test]
fn undoing_from_the_top_of_the_difference_leaves_ctrl_z_at_hand(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    write(&rig.root.path().join("a"), "a.md", "dois\n");
    run_from_palette(cx, "cmd.git_panel");
    click(cx, "git-row-0");

    click(cx, "git-diff-undo");
    accept(cx);
    assert_eq!(active(&shell, cx).as_deref(), Some("um\n"));

    keys(cx, "ctrl-z");
    assert_eq!(active(&shell, cx).as_deref(), Some("dois\n"));
}

#[gpui_kit::test]
fn a_commit_made_while_asking_asks_again(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    write(&vault, "a.md", "dois\n");
    undo_first_row(cx);
    send(&git_testing::isolated(&vault, rig.root.path()));
    write(&vault, "a.md", "três\n");

    accept(cx);
    assert_eq!(fs::read_to_string(vault.join("a.md")).unwrap(), "três\n");

    accept(cx);
    assert_eq!(fs::read_to_string(vault.join("a.md")).unwrap(), "dois\n");
}

#[gpui_kit::test]
fn cancelling_the_question_changes_nothing(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    write(&vault, "a.md", "dois\n");

    undo_first_row(cx);
    keys(cx, "escape");
    settle(cx);

    assert_eq!(fs::read_to_string(vault.join("a.md")).unwrap(), "dois\n");
}

#[gpui_kit::test]
fn an_image_shows_its_sizes_and_goes_back(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let image = vault.join("foto.png");
    fs::write(&image, b"\x89PNG\0um").unwrap();
    send(&git_testing::isolated(&vault, rig.root.path()));
    fs::write(&image, b"\x89PNG\0outra").unwrap();
    run_from_palette(cx, "cmd.git_panel");

    click(cx, "git-row-0");
    assert!(shown(cx, "git-diff"));
    assert!(!shown(cx, "git-diff-open"));
    assert_eq!(active(&shell, cx), None);

    click(cx, "git-diff-undo");
    accept(cx);

    assert_eq!(fs::read(&image).unwrap(), b"\x89PNG\0um");
}

#[gpui_kit::test]
fn a_new_file_that_is_not_a_note_opens_its_sizes(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    fs::write(rig.root.path().join("a/foto.png"), b"\x89PNG\0um").unwrap();
    run_from_palette(cx, "cmd.git_panel");

    click(cx, "git-row-0");

    assert!(shown(cx, "git-diff"));
}
