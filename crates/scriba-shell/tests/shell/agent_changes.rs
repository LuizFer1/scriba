use scriba_shell::single_instance::{Action, External};

use super::*;

fn changed(shell: &Shell, cx: &mut VisualTestContext, dir: &TempDir, names: &[&str]) {
    let paths = names.iter().map(|name| dir.path().join(name)).collect();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.external_changed(paths, window, cx));
    });
    settle(cx);
}

#[gpui_kit::test]
fn a_change_announced_by_the_agent_reloads_an_unmodified_tab(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "antes")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    std::fs::write(dir.path().join("a.md"), "depois, bem maior").unwrap();
    changed(&shell, cx, &dir, &["a.md"]);

    type_text(cx, "!");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "!depois, bem maior");
}

#[gpui_kit::test]
fn a_change_announced_by_the_agent_keeps_the_local_text_in_a_copy(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "base")]);
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "local ");
    std::fs::write(dir.path().join("a.md"), "do agente").unwrap();
    changed(&shell, cx, &dir, &["a.md"]);

    assert_eq!(content(&dir, "a.md"), "do agente");
    let copies: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.file_name().unwrap() != "a.md")
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), "local base");
}

#[gpui_kit::test]
fn an_open_request_with_a_line_opens_the_note_there(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\ndois\ntrês\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let external = External {
        vault: dir.path().to_owned(),
        action: Action::Open {
            target: "a".into(),
            create: false,
            line: Some(2),
        },
        from_link: false,
    };
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.run_external(external, window, cx));
    });
    settle(cx);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));

    type_text(cx, "X");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "um\nXdois\ntrês\n");
}
