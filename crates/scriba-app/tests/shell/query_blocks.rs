use scriba_plugin_notes::query_blocks::QueryBlocks;
use scriba_plugin_tasks::task_blocks::TaskBlocks;

use super::*;

const BLOCK: &str = "tag:#x -y";

pub(super) fn note_with(block: &str) -> String {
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

pub(super) fn shown(shell: &Shell, cx: &mut VisualTestContext, body: &str) -> Option<Vec<String>> {
    // O corpo chega ao renderizador com a quebra de linha antes da cerca.
    let body = format!("{body}\n");
    shell.read_with(cx, |shell, cx| {
        let blocks = shell.block_host::<QueryBlocks>().expect("blocos query");
        blocks.read(cx).shown(&body)
    })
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

const TASKS: &str = "not done\ndue before 2026-12-15\ngroup by note";

fn tasks_dir(block: &str) -> TempDir {
    vault(&[
        ("painel.md", &note_with(block).replace("query", "tasks")),
        (
            "a.md",
            "- [ ] a1 [due:: 2026-12-10]\n- [x] a2 [due:: 2026-12-01]\n",
        ),
        (
            "b.md",
            "- [ ] b1 [due:: 2026-12-01]\n- [ ] b2 [due:: 2027-01-01]\n",
        ),
    ])
}

fn shown_tasks(shell: &Shell, cx: &mut VisualTestContext, body: &str) -> Option<Vec<String>> {
    let body = format!("{body}\n");
    shell.read_with(cx, |shell, cx| {
        let blocks = shell.block_host::<TaskBlocks>().expect("blocos tasks");
        blocks.read(cx).shown_tasks(&body)
    })
}

#[gpui_kit::test]
fn tasks_block_lists_tasks_grouped_by_note_in_live_and_reading(cx: &mut TestAppContext) {
    let dir = tasks_dir(TASKS);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    assert_eq!(
        shown_tasks(&shell, cx, TASKS),
        Some(vec!["a1".to_owned(), "b1".to_owned()])
    );
    assert!(cx.debug_bounds("query-group-1").is_some(), "Live");
    reading(&shell, cx);
    assert!(cx.debug_bounds("query-group-1").is_some(), "Leitura");
    assert!(cx.debug_bounds("query-task-1").is_some());
    assert!(cx.debug_bounds("query-task-2").is_none());
}

#[gpui_kit::test]
fn ticking_a_task_writes_the_other_note_and_it_leaves_the_block(cx: &mut TestAppContext) {
    let dir = tasks_dir(TASKS);
    let before = std::fs::read(dir.path().join("painel.md")).unwrap();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    reading(&shell, cx);
    let bounds = cx.debug_bounds("query-task-check-0").expect("caixa");
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
    let written = std::fs::read_to_string(dir.path().join("a.md")).unwrap();
    assert!(written.starts_with("- [x] a1"), "{written}");
    assert_eq!(shown_tasks(&shell, cx, TASKS), Some(vec!["b1".to_owned()]));
    assert_eq!(std::fs::read(dir.path().join("painel.md")).unwrap(), before);
}

#[gpui_kit::test]
fn creating_a_task_elsewhere_updates_the_tasks_block(cx: &mut TestAppContext) {
    let dir = tasks_dir(TASKS);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    std::fs::write(dir.path().join("c.md"), "- [ ] c1 [due:: 2026-11-30]\n").unwrap();
    refresh(&shell, cx);
    let shown = shown_tasks(&shell, cx, TASKS).unwrap();
    assert_eq!(shown, ["a1", "b1", "c1"]);
}

#[gpui_kit::test]
fn invalid_tasks_line_warns_and_the_rest_still_works(cx: &mut TestAppContext) {
    let body = "not done\nhappens whenever\ndue before 2026-12-15";
    let dir = tasks_dir(body);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    assert_eq!(
        shown_tasks(&shell, cx, body),
        Some(vec!["b1".to_owned(), "a1".to_owned()])
    );
    assert!(cx.debug_bounds("query-warning-0").is_some());
}

#[gpui_kit::test]
fn the_keyboard_alone_opens_a_note_from_a_query_block(cx: &mut TestAppContext) {
    let dir = dir_with(BLOCK);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    reading(&shell, cx);
    run_from_palette(cx, "cmd.query_focus_results");
    keys(cx, "enter");
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
}

#[gpui_kit::test]
fn space_marks_the_focused_task_and_escape_returns_to_the_note(cx: &mut TestAppContext) {
    let block = "```tasks\nnot done\n```";
    let dir = vault(&[
        ("painel.md", &format!("# Painel\n\n{block}\n")),
        ("t.md", "- [ ] um\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    reading(&shell, cx);
    run_from_palette(cx, "cmd.query_focus_results");
    keys(cx, "space");
    assert!(content(&dir, "t.md").starts_with("- [x] um"));
    keys(cx, "escape");
    keys(cx, "enter");
    assert_eq!(active(&shell, cx).as_deref(), Some("painel.md"));
}
