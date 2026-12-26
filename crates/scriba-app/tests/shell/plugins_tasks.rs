//! O que fica na janela quando o plugin Tarefas está desligado.

use scriba_app::single_instance::{Action, External};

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

/// Todos os arquivos do vault, com o conteúdo.
fn snapshot(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(snapshot(&path));
        } else {
            let content = std::fs::read(&path).unwrap();
            files.push((path, content));
        }
    }
    files.sort();
    files
}

#[gpui_kit::test]
fn an_outside_task_is_refused_without_the_tasks_plugin(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "texto\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    turn(cx, "tasks", false);
    let before = snapshot(dir.path());

    for (note, from_link) in [(None, false), (Some("a"), false), (None, true)] {
        let external = External {
            vault: dir.path().to_owned(),
            action: Action::Task {
                text: "x".to_owned(),
                note: note.map(str::to_owned),
                due: None,
            },
            from_link,
        };
        let shown = cx.update(|window, cx| window.notifications(cx).len());
        on_shell(&shell, cx, |shell, window, cx| {
            shell.run_external(external, window, cx)
        });
        assert!(cx.update(|window, cx| window.notifications(cx).len()) > shown);
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        assert_eq!(snapshot(dir.path()), before);
    }
}
