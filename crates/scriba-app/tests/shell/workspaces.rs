use super::*;

fn run(shell: &Shell, cx: &mut VisualTestContext, id: &str) {
    on_shell(shell, cx, |w, window, cx| {
        scriba_app::commands::shell::run(w, id, window, cx)
    });
}

fn save_as(shell: &Shell, cx: &mut VisualTestContext, name: &str) {
    run(shell, cx, "workspace.save");
    type_text(cx, name);
    keys(cx, "enter");
}

fn pick(shell: &Shell, cx: &mut VisualTestContext, id: &str, name: &str) {
    run(shell, cx, id);
    type_text(cx, name);
    keys(cx, "enter");
}

fn layout(shell: &Shell, cx: &mut VisualTestContext) -> (usize, bool, bool) {
    shell.read_with(cx, |shell, _| {
        (shell.pane_count(), shell.left_open(), shell.right_open())
    })
}

fn names(shell: &Shell, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |shell, cx| {
        shell
            .store()
            .read(cx)
            .workspaces()
            .keys()
            .cloned()
            .collect()
    })
}

#[gpui_kit::test]
fn saving_and_switching_workspaces_restores_the_whole_window(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "a"), ("b.md", "b")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    open_note(&shell, cx, "b.md");
    run(&shell, cx, "tab.split");
    on_shell(&shell, cx, |w, window, cx| {
        w.open_view("backlinks", window, cx)
    });
    let writing = layout(&shell, cx);
    assert_eq!(writing.0, 2);
    save_as(&shell, cx, "Escrita");
    on_shell(&shell, cx, |w, window, cx| {
        w.close_active_tab(window, cx);
        w.toggle_sidebar(cx);
    });
    save_as(&shell, cx, "Revisão");
    let review = layout(&shell, cx);
    assert_ne!(review, writing);

    pick(&shell, cx, "workspace.load", "Escrita");
    assert_eq!(layout(&shell, cx), writing);
    assert_eq!(tabs(&shell, cx).len(), 2);
    pick(&shell, cx, "workspace.load", "Revisão");
    assert_eq!(layout(&shell, cx), review);
    assert_eq!(names(&shell, cx), ["Escrita", "Revisão"]);
}

#[gpui_kit::test]
fn switching_with_an_unsaved_note_asks_first(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "a"), ("b.md", "b")]);
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, "a.md");
    save_as(&shell, cx, "Um");
    open_note(&shell, cx, "b.md");
    type_text(cx, "mais");
    pick(&shell, cx, "workspace.load", "Um");
    assert!(has_dialog(cx));
    assert_eq!(tabs(&shell, cx), ["a.md", "b.md"]);
}

#[gpui_kit::test]
fn deleting_removes_the_workspace_from_the_list(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "a"), ("b.md", "b")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    save_as(&shell, cx, "Um");
    save_as(&shell, cx, "Dois");
    pick(&shell, cx, "workspace.delete", "Um");
    assert_eq!(names(&shell, cx), ["Dois"]);
}

#[gpui_kit::test]
fn saving_with_an_existing_name_replaces_it(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "a"), ("b.md", "b")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    save_as(&shell, cx, "Um");
    open_note(&shell, cx, "b.md");
    // O nome sugerido é o do workspace ativo: basta confirmar.
    run(&shell, cx, "workspace.save");
    keys(cx, "enter");
    assert_eq!(names(&shell, cx), ["Um"]);
    let saved = shell.read_with(cx, |s, cx| {
        s.store().read(cx).workspaces()["Um"].panes[0].tabs.len()
    });
    assert_eq!(saved, 2);
}

fn status_click(cx: &mut VisualTestContext) {
    let bounds = cx
        .debug_bounds("status-workspace")
        .expect("status-workspace");
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn the_status_item_names_the_active_workspace_and_switches_it(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "a"), ("b.md", "b")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    assert!(cx.debug_bounds("status-workspace").is_none());
    open_note(&shell, cx, "a.md");
    save_as(&shell, cx, "Escrita");
    open_note(&shell, cx, "b.md");
    save_as(&shell, cx, "Revisão");
    assert_eq!(tabs(&shell, cx), ["a.md", "b.md"]);
    pick(&shell, cx, "workspace.load", "Escrita");
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    assert!(cx.debug_bounds("status-workspace-Escrita").is_some());
    status_click(cx);
    // O primeiro `down` seleciona "Escrita"; o segundo, "Revisão".
    keys(cx, "down");
    keys(cx, "down");
    keys(cx, "enter");
    settle(cx);
    let active = shell.read_with(cx, |s, cx| {
        s.store().read(cx).active_workspace().map(str::to_owned)
    });
    assert_eq!(active.as_deref(), Some("Revisão"));
    assert_eq!(tabs(&shell, cx), ["a.md", "b.md"]);
    assert!(cx.debug_bounds("status-workspace-Revisão").is_some());
    pick(&shell, cx, "workspace.delete", "Escrita");
    pick(&shell, cx, "workspace.delete", "Revisão");
    assert!(cx.debug_bounds("status-workspace").is_none());
}
