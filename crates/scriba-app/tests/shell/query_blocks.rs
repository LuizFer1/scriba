use super::*;

const BLOCK: &str = "tag:#x -y";

fn note_with(block: &str) -> String {
    format!("# Painel\n\n```query\n{block}\n```\n\nfim\n")
}

fn dir_with(block: &str) -> TempDir {
    vault(&[
        ("painel.md", &note_with(block)),
        ("a.md", "um #x qualquer\n"),
        ("b.md", "outro #x com y\n"),
        ("c.md", "sem etiqueta\n"),
    ])
}

fn shown(shell: &Shell, cx: &mut VisualTestContext, body: &str) -> Option<Vec<String>> {
    // O corpo chega ao renderizador com a quebra de linha antes da cerca.
    let body = format!("{body}\n");
    shell.read_with(cx, |shell, cx| shell.query_blocks().read(cx).shown(&body))
}

fn reading(shell: &Shell, cx: &mut VisualTestContext) {
    on_shell(shell, cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Reading, window, cx)
    });
}

#[gpui_kit::test]
fn query_block_lists_the_right_notes_in_live_and_reading(cx: &mut TestAppContext) {
    let dir = dir_with(BLOCK);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    assert_eq!(shown(&shell, cx, BLOCK), Some(vec!["a.md".to_owned()]));
    assert!(cx.debug_bounds("query-hit-0").is_some(), "Live");
    reading(&shell, cx);
    assert!(cx.debug_bounds("query-hit-0").is_some(), "Leitura");
    assert!(cx.debug_bounds("query-hit-1").is_none());
}

#[gpui_kit::test]
fn unsupported_operator_warns_and_the_rest_still_works(cx: &mut TestAppContext) {
    let body = "tag:#x file:a";
    let dir = dir_with(body);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    let mut found = shown(&shell, cx, body).unwrap();
    found.sort();
    assert_eq!(found, ["a.md", "b.md"]);
    assert!(cx.debug_bounds("query-warning-0").is_some());
    assert!(cx.debug_bounds("query-hit-1").is_some());
}

#[gpui_kit::test]
fn creating_a_note_updates_the_block(cx: &mut TestAppContext) {
    let dir = dir_with(BLOCK);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    std::fs::write(dir.path().join("d.md"), "novo #x\n").unwrap();
    refresh(&shell, cx);
    let mut found = shown(&shell, cx, BLOCK).unwrap();
    found.sort();
    assert_eq!(found, ["a.md", "d.md"]);
}

#[gpui_kit::test]
fn clicking_a_result_opens_the_note_and_the_file_stays_the_same(cx: &mut TestAppContext) {
    let dir = dir_with(BLOCK);
    let before = std::fs::read(dir.path().join("painel.md")).unwrap();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    reading(&shell, cx);
    let bounds = cx.debug_bounds("query-hit-0").expect("resultado desenhado");
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
    keys(cx, "ctrl-w");
    assert_eq!(std::fs::read(dir.path().join("painel.md")).unwrap(), before);
}
