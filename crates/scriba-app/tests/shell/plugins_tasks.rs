//! O que fica na janela quando o plugin Tarefas está desligado.

use super::disabled_file::click;
use super::plugins::turn;
use super::*;

const TASK: &str = "intro\n\n- [ ] a [due:: 2026-01-01] [repeat:: every day]\n";

/// Os textos como o editor da nota em foco os mostra.
fn shown(shell: &Shell, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |shell, cx| {
        let editor = shell.active_editor(cx).expect("editor");
        editor.read(cx).displayed_texts().join("\n")
    })
}

#[gpui_kit::test]
fn a_checkbox_still_toggles_without_the_tasks_plugin(cx: &mut TestAppContext) {
    let dir = vault(&[("t.md", TASK)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "t.md");
    let written = "[due:: 2026-01-01]";
    assert!(!shown(&shell, cx).contains(written));

    turn(cx, "tasks", false);
    assert!(shown(&shell, cx).contains(written));
    click(cx, "task-2");
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert_eq!(text, Some(TASK.replace("[ ]", "[x]")));

    turn(cx, "tasks", true);
    assert!(!shown(&shell, cx).contains(written));
}

#[gpui_kit::test]
fn the_open_tasks_view_leaves_with_its_status(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "- [ ] um\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let open_tasks = |cx: &mut VisualTestContext| {
        on_shell(&shell, cx, |shell, window, cx| {
            shell.open_view(TASKS_VIEW, window, cx)
        });
    };
    open_tasks(cx);
    assert!(cx.debug_bounds("status-open-tasks-1").is_some());

    turn(cx, "tasks", false);
    assert!(cx.debug_bounds("status-open-tasks-1").is_none());
    assert!(cx.debug_bounds("rail-tasks").is_none());

    turn(cx, "tasks", true);
    open_tasks(cx);
    assert!(cx.debug_bounds("status-open-tasks-1").is_some());
}
