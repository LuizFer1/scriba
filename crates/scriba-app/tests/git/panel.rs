//! O painel e a barra de status em cada estado.

use super::*;

fn shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn status_bar(cx: &mut VisualTestContext) -> Option<&'static str> {
    [
        "status-git-clean",
        "status-git-pending",
        "status-git-syncing",
        "status-git-conflicts",
    ]
    .into_iter()
    .find(|selector| shown(cx, selector))
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Default::default());
    settle(cx);
}

#[gpui_kit::test]
fn a_vault_without_a_repository_offers_to_create_one(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\n")]);
    let scratch = tempfile::tempdir().unwrap();
    let (shell, cx) = window(cx, settings(&[], None));
    let root = scratch.path().to_owned();
    cx.update(|_, cx| {
        let find = move |vault: &Path| git_testing::isolated(vault, &root).locate();
        scriba_plugin_git::install_git(Arc::new(find), cx);
    });
    open_folder(&shell, cx, dir.path());
    run_from_palette(cx, "cmd.git_panel");

    assert!(shown(cx, "git-state-missing"));
    assert_eq!(status_bar(cx), None);

    click(cx, "git-action");

    // Sem quem assine, nada foi guardado, mas o repositório é do vault.
    assert!(dir.path().join(".git").is_dir());
    assert!(matches!(repository(cx), Repository::Ready(_)));
    assert!(shown(cx, "git-state-no-remote"));
    assert!(shown(cx, "git-row-0"));
}

#[gpui_kit::test]
fn an_unauthorized_repository_shows_only_the_button(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    fs::create_dir(dir.path().join(".git")).unwrap();
    let (shell, cx) = window(cx, settings(&[], None));
    open_folder(&shell, cx, dir.path());
    run_from_palette(cx, "cmd.git_panel");

    assert!(shown(cx, "git-state-unauthorized"));
    assert!(shown(cx, "git-action"));
    assert_eq!(status_bar(cx), None);
}

#[gpui_kit::test]
fn a_missing_git_is_explained(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    fs::create_dir(dir.path().join(".git")).unwrap();
    let (shell, cx) = window(cx, settings(&[dir.path().to_owned()], None));
    cx.update(|_, cx| {
        let find = |_: &Path| Err(scriba_plugin_git::GitError::NotInstalled);
        scriba_plugin_git::install_git(Arc::new(find), cx);
    });
    open_folder(&shell, cx, dir.path());
    run_from_palette(cx, "cmd.git_panel");

    assert!(shown(cx, "git-state-no-git"));
    assert_eq!(status_bar(cx), None);
}

#[gpui_kit::test]
fn the_panel_and_the_bar_follow_a_sync(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    run_from_palette(cx, "cmd.git_panel");
    assert!(shown(cx, "git-state-up-to-date"));
    assert_eq!(status_bar(cx), Some("status-git-clean"));
    assert!(!shown(cx, "git-row-0"));

    write(&rig.root.path().join("a"), "nova.md", "daqui\n");
    run_from_palette(cx, "cmd.git_panel");
    assert!(shown(cx, "git-state-pending"));
    assert_eq!(status_bar(cx), Some("status-git-pending"));
    click(cx, "git-row-0");
    let active = cx.update(|_, cx| shell.read(cx).active_text().map(str::to_owned));
    assert_eq!(active.as_deref(), Some("daqui\n"));

    ask_sync(&shell, cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(shown(cx, "git-state-syncing"));
    assert_eq!(status_bar(cx), Some("status-git-syncing"));
    settle(cx);

    assert!(shown(cx, "git-state-up-to-date"));
    assert!(service(cx, |service| service.last_sync().is_some()));
}

#[gpui_kit::test]
fn a_conflict_shows_in_the_panel_and_the_bar(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    write(&other(rig.root.path()).root, "a.md", "de lá\n");
    send(&other(rig.root.path()));
    write(&rig.root.path().join("a"), "a.md", "daqui\n");
    open_note(&shell, cx, "a.md");

    run_from_palette(cx, "cmd.git_sync");
    run_from_palette(cx, "cmd.git_panel");

    assert!(shown(cx, "git-state-conflicts"));
    assert_eq!(status_bar(cx), Some("status-git-conflicts"));
}

#[gpui_kit::test]
fn the_status_bar_opens_the_panel(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    assert!(!shown(cx, "git-state-up-to-date"));

    click(cx, "status-git-clean");

    assert!(shown(cx, "git-state-up-to-date"));
}

#[gpui_kit::test]
fn the_keyboard_walks_the_changes_and_opens_a_note(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    write(&vault, "b.md", "dois\n");
    write(&vault, "c.md", "três\n");

    run_from_palette(cx, "cmd.git_panel");
    keys(cx, "down down up down enter");

    let active = cx.update(|_, cx| shell.read(cx).active_text().map(str::to_owned));
    assert_eq!(active.as_deref(), Some("três\n"));
}
