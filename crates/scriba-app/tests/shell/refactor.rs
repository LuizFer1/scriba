use super::*;

const PARAGRAPH: &str = "Primeira ideia para o onboarding.";

fn editor_text(shell: &Shell, cx: &mut VisualTestContext) -> String {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| editor.text().to_owned())
}

/// Abre "Projeto Atlas", seleciona de `from` até o fim do parágrafo e extrai.
fn extract<'a>(
    cx: &'a mut TestAppContext,
    from: &str,
    embed: bool,
) -> (TempDir, Shell, &'a mut VisualTestContext) {
    let note = format!("---\ntags: [a]\n---\nAntes\n\n{PARAGRAPH}\n\nDepois\n");
    let dir = vault(&[("Projeto Atlas.md", &note)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Projeto Atlas.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.update(cx, |editor, cx| {
        let start = editor.text().find(from).unwrap();
        let end = editor.text().find(PARAGRAPH).unwrap() + PARAGRAPH.len();
        editor.select(start..end, cx);
    });
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.extract_to("Ideias de onboarding", embed, window, cx)
        });
    });
    settle(cx);
    (dir, shell, cx)
}

#[gpui_kit::test]
fn the_selection_becomes_a_new_note_and_a_link(cx: &mut TestAppContext) {
    let (dir, shell, cx) = extract(cx, PARAGRAPH, false);
    assert_eq!(content(&dir, "Ideias de onboarding.md"), PARAGRAPH);
    let text = editor_text(&shell, cx);
    assert!(
        text.contains("Antes\n\n[[Ideias de onboarding]]\n\nDepois"),
        "{text}"
    );
}

#[gpui_kit::test]
fn the_embed_option_leaves_an_embed(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = extract(cx, PARAGRAPH, true);
    assert!(editor_text(&shell, cx).contains("![[Ideias de onboarding]]"));
}

#[gpui_kit::test]
fn undo_returns_the_text_but_keeps_the_new_note(cx: &mut TestAppContext) {
    let (dir, shell, cx) = extract(cx, PARAGRAPH, false);
    keys(cx, "ctrl-z");
    assert!(editor_text(&shell, cx).contains(&format!("Antes\n\n{PARAGRAPH}\n\nDepois")));
    assert!(dir.path().join("Ideias de onboarding.md").exists());
}

#[gpui_kit::test]
fn the_frontmatter_is_not_copied_and_stays_in_the_source(cx: &mut TestAppContext) {
    let (dir, shell, cx) = extract(cx, "---", false);
    assert_eq!(
        content(&dir, "Ideias de onboarding.md"),
        format!("Antes\n\n{PARAGRAPH}")
    );
    let text = editor_text(&shell, cx);
    assert!(
        text.starts_with("---\ntags: [a]\n---\n[[Ideias de onboarding]]"),
        "{text}"
    );
}

#[gpui_kit::test]
fn dashes_in_the_middle_of_a_note_are_copied(cx: &mut TestAppContext) {
    let dir = vault(&[("Projeto Atlas.md", "Antes\n---\nfoo\n---\nbar\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Projeto Atlas.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.update(cx, |editor, cx| editor.select(6..editor.text().len(), cx));
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.extract_to("Trecho", false, window, cx)
        });
    });
    settle(cx);
    assert_eq!(content(&dir, "Trecho.md"), "---\nfoo\n---\nbar\n");
}

#[gpui_kit::test]
fn nothing_happens_in_reading_mode(cx: &mut TestAppContext) {
    let dir = vault(&[("Projeto Atlas.md", "texto\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Projeto Atlas.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.update(cx, |editor, cx| {
        editor.select(0..5, cx);
        editor.set_mode(scriba_app::editor::EditorMode::Reading, cx)
    });
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.extract_to("Trecho", false, window, cx)
        });
    });
    settle(cx);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(editor_text(&shell, cx), "texto\n");
}

#[gpui_kit::test]
fn a_name_with_a_slash_is_refused(cx: &mut TestAppContext) {
    let (dir, shell, cx) = extract(cx, PARAGRAPH, false);
    editor_select_all(&shell, cx);
    cx.update(|window, cx| {
        let done = shell.update(cx, |shell, cx| shell.extract_to("a/b", false, window, cx));
        assert!(!done);
    });
    assert!(!dir.path().join("a").exists());
}

fn editor_select_all(shell: &Shell, cx: &mut VisualTestContext) {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.update(cx, |editor, cx| editor.select(0..editor.text().len(), cx));
}

#[gpui_kit::test]
fn without_a_selection_it_warns_and_creates_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("Projeto Atlas.md", "texto\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Projeto Atlas.md");
    run_from_palette(cx, "cmd.note_extract");
    assert!(!has_dialog(cx));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(editor_text(&shell, cx), "texto\n");
}

fn merge_vault<'a>(cx: &'a mut TestAppContext) -> (TempDir, Shell, &'a mut VisualTestContext) {
    let dir = vault(&[
        ("A.md", "---\ntags: [x]\n---\nCorpo de A\n"),
        ("B.md", "Corpo de B\n"),
        ("C.md", "[[A]] [[A#H]] ![[A]]\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "A.md");
    (dir, shell, cx)
}

fn confirm_merge(shell: &Shell, cx: &mut VisualTestContext) {
    on_shell(shell, cx, |shell, window, cx| {
        shell.confirm_merge(vault_path("A.md"), vault_path("B.md"), window, cx)
    });
}

#[gpui_kit::test]
fn merging_moves_the_body_and_the_links_and_trashes_the_source(cx: &mut TestAppContext) {
    let (dir, shell, cx) = merge_vault(cx);
    confirm_merge(&shell, cx);
    assert!(has_dialog(cx));
    keys(cx, "enter");
    wait(cx, 2);
    assert_eq!(content(&dir, "B.md"), "Corpo de B\n\nCorpo de A\n");
    assert_eq!(content(&dir, "C.md"), "[[B]] [[B#H]] ![[B]]\n");
    assert!(!dir.path().join("A.md").exists());
    assert_eq!(tabs(&shell, cx), ["B.md"]);
}

#[gpui_kit::test]
fn cancelling_the_merge_changes_nothing(cx: &mut TestAppContext) {
    let (dir, shell, cx) = merge_vault(cx);
    confirm_merge(&shell, cx);
    keys(cx, "escape");
    assert!(!has_dialog(cx));
    assert!(dir.path().join("A.md").exists());
    assert_eq!(content(&dir, "B.md"), "Corpo de B\n");
    assert_eq!(content(&dir, "C.md"), "[[A]] [[A#H]] ![[A]]\n");
}

#[gpui_kit::test]
fn merge_is_in_the_palette(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = merge_vault(cx);
    run_from_palette(cx, "cmd.note_merge");
    assert!(has_dialog(cx));
}
