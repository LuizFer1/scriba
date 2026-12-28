//! O painel e a barra de status em cada estado.

use super::*;

pub(super) fn status_bar(cx: &mut VisualTestContext) -> Option<&'static str> {
    [
        "status-git-clean",
        "status-git-pending",
        "status-git-stopped",
        "status-git-syncing",
        "status-git-conflicts",
    ]
    .into_iter()
    .find(|selector| shown(cx, selector))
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
fn the_state_wraps_inside_the_panel(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    run_from_palette(cx, "cmd.git_sync");
    write(&rig.root.path().join("a"), "a.md", "dois\n");
    run_from_palette(cx, "cmd.git_panel");

    // "1 mudança para enviar. Última vez hoje, 12:00." passa da largura.
    let mut right = |id| cx.debug_bounds(id).unwrap().right();
    assert!(right("git-state-text") <= right("git-state-pending"));
}

#[gpui_kit::test]
fn a_first_commit_that_fails_still_leaves_the_vault_authorized(cx: &mut TestAppContext) {
    use scriba_plugin_git::{GitError, Stop};
    let dir = vault(&[("a.md", "um\n")]);
    let scratch = tempfile::tempdir().unwrap();
    // Assinar com um programa que não existe derruba o commit.
    let config = "[user]\n\tname = Ana\n\temail = ana@exemplo.org\n\
                  [commit]\n\tgpgsign = true\n[gpg]\n\tprogram = nao-existe\n";
    fs::write(scratch.path().join("gitconfig"), config).unwrap();
    let (shell, cx) = window(cx, settings(&[], None));
    let root = scratch.path().to_owned();
    cx.update(|_, cx| {
        let find = move |vault: &Path| git_testing::isolated(vault, &root).locate();
        scriba_plugin_git::install_git(Arc::new(find), cx);
    });
    open_folder(&shell, cx, dir.path());
    run_from_palette(cx, "cmd.git_panel");

    click(cx, "git-action");

    assert!(matches!(repository(cx), Repository::Ready(_)));
    assert!(service(cx, |service| matches!(
        service.stop(),
        Some(Stop::Error(error)) if *error != GitError::Identity
    )));
}

#[gpui_kit::test]
fn a_repository_in_the_middle_of_a_merge_is_explained(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    write(&rig.root.path().join("a"), ".git/MERGE_HEAD", "");

    run_from_palette(cx, "cmd.git_panel");

    use scriba_plugin_git::GitError;
    assert!(matches!(
        repository(cx),
        Repository::Failed(GitError::Busy(_))
    ));
    assert!(shown(cx, "git-state-failed"));
    assert_eq!(status_bar(cx), None);
}

#[gpui_kit::test]
fn the_selection_follows_the_note_when_the_list_changes(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    write(&vault, "c.md", "três\n");
    write(&vault, "d.md", "quatro\n");
    run_from_palette(cx, "cmd.git_panel");
    keys(cx, "down");

    write(&vault, "b.md", "dois\n");
    run_from_palette(cx, "cmd.git_panel");
    keys(cx, "enter");
    let active = cx.update(|_, cx| shell.read(cx).active_text().map(str::to_owned));
    assert_eq!(active.as_deref(), Some("três\n"));

    // A escolhida sai da lista: nenhuma outra toma o lugar dela.
    open_note(&shell, cx, "a.md");
    fs::remove_file(vault.join("c.md")).unwrap();
    run_from_palette(cx, "cmd.git_panel");
    keys(cx, "enter");
    let active = cx.update(|_, cx| shell.read(cx).active_text().map(str::to_owned));
    assert_eq!(active.as_deref(), Some("um\n"));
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
    use scriba_plugin_git::GitError;
    a_failure_is_explained(cx, GitError::NotInstalled, "git-state-no-git");
}

#[gpui_kit::test]
fn an_old_git_is_explained(cx: &mut TestAppContext) {
    use scriba_plugin_git::GitError;
    let error = GitError::TooOld("2.30.0".to_owned());
    a_failure_is_explained(cx, error, "git-state-failed");
}

#[gpui_kit::test]
fn a_busy_repository_is_explained(cx: &mut TestAppContext) {
    use scriba_plugin_git::{GitError, Operation};
    let error = GitError::Busy(Operation::IndexLock);
    a_failure_is_explained(cx, error, "git-state-failed");
}

fn a_failure_is_explained(
    cx: &mut TestAppContext,
    error: scriba_plugin_git::GitError,
    state: &'static str,
) {
    let dir = vault(&[("a.md", "x\n")]);
    fs::create_dir(dir.path().join(".git")).unwrap();
    let (shell, cx) = window(cx, settings(&[dir.path().to_owned()], None));
    cx.update(|_, cx| {
        let find = move |_: &Path| Err(error.clone());
        scriba_plugin_git::install_git(Arc::new(find), cx);
    });
    open_folder(&shell, cx, dir.path());
    run_from_palette(cx, "cmd.git_panel");

    assert!(shown(cx, state));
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
    click(cx, "git-later");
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

/// A janela em "a", autorizado, sem o ramo de lá e sem o servidor.
pub(super) fn never_sent<'a>(
    cx: &'a mut TestAppContext,
    root: &Path,
    remote: bool,
) -> (Shell, &'a mut VisualTestContext) {
    let a = computer(root, "a");
    if !remote {
        run(&a, &["remote", "remove", "origin"]);
    }
    write(&a.root, "a.md", "um\n");
    let (shell, cx) = window(cx, settings(std::slice::from_ref(&a.root), None));
    let scratch = root.to_owned();
    cx.update(|_, cx| {
        let find = move |vault: &Path| git_testing::isolated(vault, &scratch).locate();
        scriba_plugin_git::install_git(Arc::new(find), cx);
    });
    open_folder(&shell, cx, &a.root);
    (shell, cx)
}

#[gpui_kit::test]
fn a_first_sync_without_the_server_leaves_it_to_send(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (_, cx) = never_sent(cx, root.path(), true);

    run_from_palette(cx, "cmd.git_sync");
    run_from_palette(cx, "cmd.git_panel");

    assert!(service(cx, |service| service.stop().is_some()));
    assert!(shown(cx, "git-state-pending"));
    assert_eq!(status_bar(cx), Some("status-git-pending"));
}

#[gpui_kit::test]
fn a_failed_sync_is_not_up_to_date(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    fs::rename(
        rig.root.path().join("servidor.git"),
        rig.root.path().join("fora.git"),
    )
    .unwrap();

    run_from_palette(cx, "cmd.git_sync");
    run_from_palette(cx, "cmd.git_panel");

    assert!(shown(cx, "git-state-stopped"));
    assert_eq!(status_bar(cx), Some("status-git-stopped"));
}

#[gpui_kit::test]
fn an_address_given_after_saving_leaves_it_to_send(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (_, cx) = never_sent(cx, root.path(), false);
    run_from_palette(cx, "cmd.git_sync");
    run_from_palette(cx, "cmd.git_panel");
    assert!(shown(cx, "git-state-no-remote"));
    // O atalho da linha pede só o endereço.
    click(cx, "git-address");
    assert!(shown(cx, "git-ask-address"));
    keys(cx, "escape");
    settle(cx);

    let a = git_testing::isolated(&root.path().join("a"), root.path());
    a.set_remote(root.path().join("servidor.git").to_str().unwrap())
        .unwrap();
    run_from_palette(cx, "cmd.git_panel");

    assert!(shown(cx, "git-state-pending"));
    assert_eq!(status_bar(cx), Some("status-git-pending"));
}

#[gpui_kit::test]
fn settings_and_deleted_notes_open_nothing(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n"), ("b.md", "dois\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    open_note(&shell, cx, "a.md");
    fs::remove_file(vault.join("b.md")).unwrap();
    write(&vault, ".scriba/types.json", "{}");
    run_from_palette(cx, "cmd.git_panel");

    // A nota apagada e, depois dela, as configurações.
    for row in ["git-row-0", "git-row-1"] {
        click(cx, row);
        keys(cx, "enter");
        let active = cx.update(|_, cx| shell.read(cx).active_text().map(str::to_owned));
        assert_eq!(active.as_deref(), Some("um\n"), "{row}");
    }
}
