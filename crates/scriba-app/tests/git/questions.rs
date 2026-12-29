//! As perguntas e os avisos: quem pediu vê a pergunta, a sincronização sozinha
//! só deixa o aviso na janela.

use gpui_kit::component::WindowExt as _;
use scriba_plugin_git::{GitError, Stop};

use super::panel::{never_sent, status_bar};
use super::*;

/// "a" e "b" mudam a mesma linha de cada nota, e "b" envia.
fn diverge(root: &Path, notes: &[&str]) {
    for note in notes {
        write(&other(root).root, note, "de lá\n");
        write(&root.join("a"), note, "daqui\n");
    }
    send(&other(root));
}

fn stop(cx: &mut VisualTestContext) -> Option<Stop> {
    service(cx, |service| service.stop().cloned())
}

fn hook(vault: &Path, name: &str, script: &str) {
    let path = vault.join(".git/hooks").join(name);
    write(vault, &format!(".git/hooks/{name}"), script);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert!(path.is_file());
}

/// Clica no botão do aviso, depois que ele acaba de descer: antes, está atrás
/// da barra de título.
fn answer_warning(cx: &mut VisualTestContext) {
    wait(cx, 1);
    click(cx, "git-warning-action");
}

#[gpui_kit::test]
fn an_asked_conflict_asks_and_keeps_both(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    diverge(rig.root.path(), &["a.md"]);

    run_from_palette(cx, "cmd.git_sync");

    assert!(shown(cx, "git-ask-conflict"));
    assert!(!shown(cx, "git-use-all"));
    assert!(!shown(cx, "git-ask-folder"));
    click(cx, "git-ask-diff");
    assert!(shown(cx, "git-ask-difference"));

    click(cx, "git-resolve");

    assert!(!shown(cx, "git-ask-conflict"));
    assert_eq!(stop(cx), None);
    let mut texts = notes(&vault);
    texts.sort();
    assert_eq!(texts, ["daqui\n", "de lá\n"]);
}

#[gpui_kit::test]
fn the_arrows_choose_an_answer(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n"), ("b.md", "dois\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    diverge(rig.root.path(), &["a.md", "b.md"]);
    run_from_palette(cx, "cmd.git_sync");
    click(cx, "git-choice-both");

    // A nota seguinte começa de "Guardar as duas".
    keys(cx, "down enter down down down up enter");
    settle(cx);

    assert!(!shown(cx, "git-ask-conflict"));
    assert_eq!(notes(&vault), ["daqui\n", "daqui\n"]);
}

#[gpui_kit::test]
fn a_deleted_note_offers_two_answers_and_stays_by_default(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n"), ("b.md", "dois\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    diverge(rig.root.path(), &["b.md"]);
    // "a.md" apagada aqui e mudada lá; "b.md", na mesma linha.
    write(&other(rig.root.path()).root, "a.md", "de lá\n");
    send(&other(rig.root.path()));
    fs::remove_file(vault.join("a.md")).unwrap();
    run_from_palette(cx, "cmd.git_sync");

    assert!(shown(cx, "git-choice-theirs"));
    assert!(!shown(cx, "git-choice-both"));
    click(cx, "git-resolve");
    assert!(shown(cx, "git-choice-both"));
    click(cx, "git-choice-ours");
    click(cx, "git-resolve");
    settle(cx);

    assert!(!shown(cx, "git-ask-conflict"));
    let read = |name| fs::read_to_string(vault.join(name)).unwrap();
    assert_eq!(
        (read("a.md"), read("b.md")),
        ("de lá\n".into(), "daqui\n".into())
    );
}

#[gpui_kit::test]
fn a_long_difference_says_how_much_is_left_out(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    let root = rig.root.path();
    let lines = |text: &str| format!("{text}\n").repeat(200);
    write(&other(root).root, "a.md", &lines("de lá"));
    write(&root.join("a"), "a.md", &lines("daqui"));
    send(&other(root));
    run_from_palette(cx, "cmd.git_sync");

    click(cx, "git-ask-diff");

    // 400 linhas mudadas, e a pergunta mostra 300.
    assert!(shown(cx, "git-ask-left-out"));
    let saw = |id: &'static str| shown(cx, id);
    assert_eq!(
        ["git-diff-line-299", "git-diff-line-300"].map(saw),
        [true, false]
    );
}

#[gpui_kit::test]
fn a_conflict_left_for_later_is_asked_on_the_next_sync(cx: &mut TestAppContext) {
    let rig = rig(cx, &[(".trash/a.md", "um\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    diverge(rig.root.path(), &[".trash/a.md"]);
    run_from_palette(cx, "cmd.git_sync");
    assert!(shown(cx, "git-ask-folder"));

    click(cx, "git-later");
    assert_eq!(status_bar(cx), Some("status-git-conflicts"));
    run_from_palette(cx, "cmd.git_sync");

    click(cx, "git-choice-theirs");
    click(cx, "git-resolve");
    let text = fs::read_to_string(vault.join(".trash/a.md")).unwrap();
    assert_eq!(text, "de lá\n");
}

#[gpui_kit::test]
fn one_answer_can_serve_every_conflict(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n"), ("b.md", "dois\n")]);
    let cx = rig.cx;
    diverge(rig.root.path(), &["a.md", "b.md"]);
    run_from_palette(cx, "cmd.git_sync");

    click(cx, "git-choice-theirs");
    click(cx, "git-use-all");
    click(cx, "git-resolve");

    assert!(!shown(cx, "git-ask-conflict"));
    assert_eq!(notes(&rig.root.path().join("a")), ["de lá\n", "de lá\n"]);
}

#[gpui_kit::test]
fn one_answer_for_all_still_asks_before_deleting(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "1\n"), ("b.md", "2\n"), ("c.md", "3\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    write(&vault, "b.md", "daqui\n");
    fs::remove_file(other(rig.root.path()).root.join("b.md")).unwrap();
    diverge(rig.root.path(), &["a.md", "c.md"]);
    run_from_palette(cx, "cmd.git_sync");

    click(cx, "git-choice-theirs");
    click(cx, "git-use-all");
    click(cx, "git-resolve");

    // "b.md", apagada lá: perguntada, e a resposta não se estende.
    assert!(shown(cx, "git-ask-conflict"));
    assert!(!shown(cx, "git-choice-both"));
    assert!(!shown(cx, "git-use-all"));
    click(cx, "git-resolve");
    settle(cx);

    assert!(!shown(cx, "git-ask-conflict"));
    let read = |name| fs::read_to_string(vault.join(name)).unwrap();
    let texts = [read("a.md"), read("b.md"), read("c.md")];
    assert_eq!(texts, ["de lá\n", "daqui\n", "de lá\n"]);
}

#[gpui_kit::test]
fn a_sync_on_its_own_never_asks(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    diverge(rig.root.path(), &["a.md"]);

    sync_alone(&shell, cx);
    settle(cx);
    run_from_palette(cx, "cmd.git_panel");

    assert!(!shown(cx, "git-ask-conflict"));
    assert_eq!(status_bar(cx), Some("status-git-conflicts"));
}

/// Fecha os avisos da janela e espera saírem.
fn dismiss_notices(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.clear_notifications(cx));
    wait(cx, 2);
}

#[gpui_kit::test]
fn a_sync_on_its_own_warns_once_until_the_state_changes(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (shell, cx) = never_sent(cx, root.path(), true);
    sync_alone(&shell, cx);
    settle(cx);
    assert!(shown(cx, "git-warn-offline"));

    dismiss_notices(cx);
    sync_alone(&shell, cx);
    settle(cx);
    assert!(!shown(cx, "git-warn-offline"));

    // Pedido, o aviso volta.
    run_from_palette(cx, "cmd.git_sync");
    assert!(shown(cx, "git-warn-offline"));

    // Outro estado é dito, mesmo sozinho.
    dismiss_notices(cx);
    hook(
        &root.path().join("a"),
        "pre-commit",
        "#!/bin/sh\necho 'fatal: Authentication failed' >&2\nexit 1\n",
    );
    write(&root.path().join("a"), "a.md", "dois\n");
    sync_alone(&shell, cx);
    settle(cx);
    assert!(shown(cx, "git-warn-denied"));
}

#[gpui_kit::test]
fn another_history_is_joined_only_when_accepted(cx: &mut TestAppContext) {
    let root = repositories(&[("b.md", "de lá\n")]);
    fs::remove_dir_all(root.path().join("a")).unwrap();
    let (_, cx) = never_sent(cx, root.path(), true);
    run_from_palette(cx, "cmd.git_sync");

    assert!(shown(cx, "git-ask-history"));
    click(cx, "git-join-cancel");
    assert!(!root.path().join("a/b.md").exists());

    run_from_palette(cx, "cmd.git_sync");
    click(cx, "git-join");

    assert_eq!(stop(cx), None);
    assert!(root.path().join("a/b.md").exists());
}

#[gpui_kit::test]
fn who_signs_is_asked_the_first_time(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    let git = git_testing::isolated(&vault, rig.root.path());
    run(&git, &["config", "--unset", "user.name"]);
    run(&git, &["config", "--unset", "user.email"]);
    write(&vault, "a.md", "dois\n");

    run_from_palette(cx, "cmd.git_sync");
    assert!(shown(cx, "git-ask-signer"));
    // Sem os dois campos, nada acontece.
    click(cx, "git-sign");
    assert!(shown(cx, "git-ask-signer"));

    type_text(cx, "Bia");
    keys(cx, "tab");
    type_text(cx, "bia@exemplo.org");
    click(cx, "git-sign");

    assert!(!shown(cx, "git-ask-signer"));
    assert_eq!(stop(cx), None);
    assert_eq!(
        run(&git, &["log", "-1", "--format=%an %ae"]),
        "Bia bia@exemplo.org"
    );
}

#[gpui_kit::test]
fn a_refused_access_shows_the_answer_without_the_password(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let cx = rig.cx;
    let vault = rig.root.path().join("a");
    hook(
        &vault,
        "pre-commit",
        "#!/bin/sh\necho \"fatal: Authentication failed for 'https://ana:segredo@exemplo.org/'\" >&2\nexit 1\n",
    );
    write(&vault, "a.md", "dois\n");

    run_from_palette(cx, "cmd.git_sync");

    assert!(shown(cx, "git-warn-denied"));
    answer_warning(cx);
    assert!(shown(cx, "git-response"));
    click(cx, "git-copy");
    let copied = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap();
    assert!(copied.contains("Authentication failed for 'https://…@exemplo.org/'"));
    assert!(!copied.contains("segredo"));
    click(cx, "git-close");
    assert!(!shown(cx, "git-response"));
}

#[gpui_kit::test]
fn a_send_refused_three_times_starts_over_and_then_warns(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    hook(
        &vault,
        "pre-push",
        "#!/bin/sh\necho '! [rejected] main -> main (fetch first)' >&2\nexit 1\n",
    );
    write(&vault, "a.md", "dois\n");
    let retried = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = retried.clone();
    let _watch = cx.update(|_, cx| {
        let service = scriba_plugin_git::shared(cx);
        cx.observe(&service, move |service, cx| {
            seen.set(seen.get() || service.read(cx).retrying());
        })
    });

    ask_sync(&shell, cx);
    settle(cx);

    assert!(retried.get());
    assert_eq!(stop(cx), Some(Stop::Error(GitError::Rejected)));
    assert!(shown(cx, "git-warn-rejected"));
}

#[gpui_kit::test]
fn a_send_refused_on_its_own_is_warned_once(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    hook(
        &vault,
        "pre-push",
        "#!/bin/sh\necho '! [rejected] main -> main (fetch first)' >&2\nexit 1\n",
    );
    write(&vault, "a.md", "dois\n");

    sync_alone(&shell, cx);
    settle(cx);
    assert!(shown(cx, "git-warn-rejected"));

    dismiss_notices(cx);
    sync_alone(&shell, cx);
    settle(cx);
    assert!(!shown(cx, "git-warn-rejected"));
    assert!(!shown(cx, "git-warn-advanced"));
}

#[gpui_kit::test]
fn another_history_found_on_its_own_is_warned(cx: &mut TestAppContext) {
    let root = repositories(&[("b.md", "de lá\n")]);
    fs::remove_dir_all(root.path().join("a")).unwrap();
    let (shell, cx) = never_sent(cx, root.path(), true);

    sync_alone(&shell, cx);
    settle(cx);
    assert!(!shown(cx, "git-ask-history"));
    assert!(shown(cx, "git-warn-history"));

    answer_warning(cx);
    assert!(shown(cx, "git-ask-history"));

    // Logo ao abrir, o foco está em "Cancelar": o Enter da digitação não
    // descarta a pergunta nem junta.
    keys(cx, "enter");
    assert!(shown(cx, "git-ask-history"));
    assert!(!root.path().join("a/b.md").exists());

    // O Tab leva o foco a "Juntar", e o Enter junta.
    keys(cx, "tab");
    keys(cx, "enter");
    assert!(!shown(cx, "git-ask-history"));
    assert_eq!(stop(cx), None);
    assert!(root.path().join("a/b.md").exists());
}

#[gpui_kit::test]
fn with_another_dialog_open_the_question_becomes_a_notice(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let git = git_testing::isolated(&vault, rig.root.path());
    run(&git, &["config", "--unset", "user.name"]);
    run(&git, &["config", "--unset", "user.email"]);
    write(&vault, "a.md", "dois\n");

    ask_sync(&shell, cx);
    cx.update(|window, cx| window.open_dialog(cx, |dialog, _, _| dialog));
    settle(cx);

    assert!(!shown(cx, "git-ask-signer"));
    assert!(shown(cx, "git-warn-signer"));

    // Já dito, sozinho não se repete.
    cx.update(|window, cx| window.close_dialog(cx));
    dismiss_notices(cx);
    sync_alone(&shell, cx);
    settle(cx);
    assert!(!shown(cx, "git-warn-signer"));
}

#[gpui_kit::test]
fn taking_the_authorization_away_removes_the_notice(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (_, cx) = never_sent(cx, root.path(), true);
    run_from_palette(cx, "cmd.git_sync");
    assert!(shown(cx, "git-warn-offline"));

    cx.update(|_, cx| scriba_plugin_git::authorize(false, cx));
    wait(cx, 2);

    assert!(!shown(cx, "git-warn-offline"));
}

#[gpui_kit::test]
fn a_missing_signer_found_on_its_own_is_warned(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let git = git_testing::isolated(&vault, rig.root.path());
    run(&git, &["config", "--unset", "user.name"]);
    run(&git, &["config", "--unset", "user.email"]);
    write(&vault, "a.md", "dois\n");

    sync_alone(&shell, cx);
    settle(cx);
    assert!(!shown(cx, "git-ask-signer"));
    assert!(shown(cx, "git-warn-signer"));

    answer_warning(cx);
    assert!(shown(cx, "git-ask-signer"));

    // Deixada para depois, é avisada uma vez.
    click(cx, "git-later");
    dismiss_notices(cx);
    sync_alone(&shell, cx);
    settle(cx);
    assert!(shown(cx, "git-warn-signer"));
    dismiss_notices(cx);
    sync_alone(&shell, cx);
    settle(cx);
    assert!(!shown(cx, "git-warn-signer"));
}

#[gpui_kit::test]
fn another_vault_takes_the_notice_away(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (shell, cx) = never_sent(cx, root.path(), true);
    run_from_palette(cx, "cmd.git_sync");
    assert!(shown(cx, "git-warn-offline"));
    let elsewhere = testing::vault(&[("c.md", "c\n")]);

    open_folder(&shell, cx, elsewhere.path());
    wait(cx, 2);

    assert!(!shown(cx, "git-warn-offline"));
}

#[gpui_kit::test]
fn without_the_server_the_notice_offers_to_try_again(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (_, cx) = never_sent(cx, root.path(), true);

    run_from_palette(cx, "cmd.git_sync");

    assert!(shown(cx, "git-warn-offline"));
    fs::create_dir(root.path().join("servidor.git")).unwrap();
    run(
        &server(root.path()),
        &["init", "--quiet", "--bare", "-b", "main"],
    );
    answer_warning(cx);
    assert_eq!(stop(cx), None);
    // O aviso sai com uma animação.
    wait(cx, 2);
    assert!(!shown(cx, "git-warn-offline"));
}

#[gpui_kit::test]
fn a_vault_inside_a_larger_repository_says_so(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let outer = computer(root.path(), "fora");
    let vault = outer.root.join("notas");
    write(&vault, "a.md", "um\n");
    let (shell, cx) = window(cx, settings(std::slice::from_ref(&vault), None));
    let scratch = root.path().to_owned();
    cx.update(|_, cx| {
        let find = move |vault: &Path| git_testing::isolated(vault, &scratch).locate();
        scriba_plugin_git::install_git(Arc::new(find), cx);
    });
    open_folder(&shell, cx, &vault);

    run_from_palette(cx, "cmd.git_panel");

    assert!(shown(cx, "git-nested"));
}
