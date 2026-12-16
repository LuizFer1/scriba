use super::*;

const NOTES: [(&str, &str); 3] = [
    ("Projeto Atlas.md", "# Projeto Atlas\n"),
    ("Ideias.md", "um artigo útil para o projeto atlas\n"),
    ("Privado/Segredo.md", "o projeto atlas é segredo\n"),
];

fn counts(shell: &Shell, cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| shell.read(cx).unlinked_mention_count(cx))
}

fn open_section<'a>(
    cx: &'a mut TestAppContext,
    excluded: &[&str],
) -> (Shell, TempDir, &'a mut VisualTestContext) {
    let dir = vault(&NOTES);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let store = cx.update(|_, cx| shell.read(cx).store().clone());
    let folders: Vec<String> = excluded.iter().map(|f| (*f).to_owned()).collect();
    cx.update(|_, cx| {
        store.update(cx, |store, cx| {
            store.update_config(|config| config.excluded_folders = folders, cx)
        })
    });
    open_note(&shell, cx, "Projeto Atlas.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("backlinks", window, cx)
    });
    (shell, dir, cx)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn nothing_is_computed_while_the_section_is_closed(cx: &mut TestAppContext) {
    let (shell, _dir, cx) = open_section(cx, &[]);
    assert_eq!(counts(&shell, cx), 0);
    click(cx, "mentions-toggle");
    assert_eq!(counts(&shell, cx), 2);
    click(cx, "mentions-toggle");
    assert_eq!(counts(&shell, cx), 0);
}

#[gpui_kit::test]
fn clicking_a_mention_opens_the_note_on_the_excerpt(cx: &mut TestAppContext) {
    let (shell, _dir, cx) = open_section(cx, &["Privado"]);
    click(cx, "mentions-toggle");
    assert_eq!(counts(&shell, cx), 1);
    click(cx, "mention-source-0");
    assert_eq!(active(&shell, cx).as_deref(), Some("Ideias.md"));
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| {
        assert_eq!(&editor.text()[editor.selection()], "projeto atlas")
    });
}
