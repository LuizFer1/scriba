use scriba_app::single_instance::{Action, External, Request};
use scriba_app::views::daily;
use scriba_plugin_tasks::task_blocks::TaskBlocks;
use scriba_plugin_tasks::task_facts;

use super::*;

fn run(shell: &Shell, cx: &mut VisualTestContext, vault: &Path, action: Action, from_link: bool) {
    let external = External {
        vault: vault.to_owned(),
        action,
        from_link,
    };
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.run_external(external, window, cx));
    });
    settle(cx);
}

fn open_action(target: &str, create: bool) -> Action {
    Action::Open {
        target: target.into(),
        create,
        line: None,
    }
}

fn new_action(name: &str, content: &str) -> Action {
    Action::New {
        name: name.into(),
        content: content.into(),
    }
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn an_open_request_opens_the_note_as_the_active_tab(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    run(&shell, cx, dir.path(), open_action("b", false), true);
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    assert_eq!(tabs(&shell, cx), ["a.md", "b.md"]);
}

#[gpui_kit::test]
fn opening_a_missing_note_warns_and_creates_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), open_action("fantasma", false), true);
    assert!(!dir.path().join("fantasma.md").exists());
    assert!(tabs(&shell, cx).is_empty());
    assert!(cx.update(|window, cx| window.notifications(cx).len()) > 0);
}

#[gpui_kit::test]
fn open_with_create_makes_an_empty_note_and_opens_it(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), open_action("nova", true), true);
    assert_eq!(content(&dir, "nova.md"), "");
    assert_eq!(active(&shell, cx).as_deref(), Some("nova.md"));
}

#[gpui_kit::test]
fn a_new_note_from_a_link_is_created_only_after_accepting(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(
        &shell,
        cx,
        dir.path(),
        new_action("ideia", "# Ideia\n"),
        true,
    );
    assert!(has_dialog(cx));
    assert!(cx.debug_bounds("external-content").is_some());
    assert!(!dir.path().join("ideia.md").exists());
    click(cx, "external-ok");
    assert!(!has_dialog(cx));
    assert_eq!(content(&dir, "ideia.md"), "# Ideia\n");
    assert_eq!(active(&shell, cx).as_deref(), Some("ideia.md"));
}

#[gpui_kit::test]
fn declining_or_escape_creates_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), new_action("ideia", "x"), true);
    click(cx, "external-cancel");
    assert!(!has_dialog(cx));
    run(&shell, cx, dir.path(), new_action("ideia", "x"), true);
    keys(cx, "escape");
    assert!(!has_dialog(cx));
    assert!(!dir.path().join("ideia.md").exists());
    assert!(tabs(&shell, cx).is_empty());
}

#[gpui_kit::test]
fn a_new_note_from_the_command_line_is_created_without_a_dialog(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), new_action("ideia", "oi"), false);
    assert!(!has_dialog(cx));
    assert_eq!(content(&dir, "ideia.md"), "oi");
    assert_eq!(active(&shell, cx).as_deref(), Some("ideia.md"));
}

#[gpui_kit::test]
fn a_new_note_never_overwrites_an_existing_one(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "original")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), new_action("a", "troca"), false);
    run(&shell, cx, dir.path(), new_action("a", "troca"), true);
    assert!(!has_dialog(cx));
    assert_eq!(content(&dir, "a.md"), "original");
}

#[gpui_kit::test]
fn an_open_request_in_another_vault_switches_to_it(cx: &mut TestAppContext) {
    let first = vault(&[("a.md", "")]);
    let second = vault(&[("outra.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), first.path());
    run(&shell, cx, second.path(), open_action("outra", false), true);
    assert_eq!(active(&shell, cx).as_deref(), Some("outra.md"));
    let root = cx.update(|_, cx| {
        shell
            .read(cx)
            .vault()
            .read(cx)
            .fs
            .as_ref()
            .map(|fs| fs.root().to_owned())
    });
    assert_eq!(
        root,
        scriba_app::workspace::fs::VaultFs::open(second.path())
            .ok()
            .map(|fs| fs.root().to_owned())
    );
}

fn task_action(text: &str, note: Option<&str>, due: Option<&str>) -> Action {
    Action::Task {
        text: text.into(),
        note: note.map(Into::into),
        due: due.map(Into::into),
    }
}

fn open_tasks(shell: &Shell, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |shell, cx| {
        shell
            .block_host::<TaskBlocks>()
            .expect("blocos tasks")
            .read(cx)
            .shown_tasks("not done\n")
            .unwrap_or_default()
    })
}

#[gpui_kit::test]
fn task_add_appends_to_the_note_and_the_panel_shows_it(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("a.md", "texto\n"),
        ("painel.md", "# Painel\n\n```tasks\nnot done\n```\n\nfim\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "painel.md");
    run(
        &shell,
        cx,
        dir.path(),
        task_action("comprar pão", Some("a"), None),
        false,
    );
    assert_eq!(content(&dir, "a.md"), "texto\n- [ ] comprar pão\n");
    assert_eq!(open_tasks(&shell, cx), ["comprar pão"]);
}

#[gpui_kit::test]
fn task_add_with_a_due_date_writes_the_due_field(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(
        &shell,
        cx,
        dir.path(),
        task_action("x", Some("a"), Some("2026-12-31")),
        false,
    );
    assert_eq!(content(&dir, "a.md"), "- [ ] x [due:: 2026-12-31]\n");
}

#[gpui_kit::test]
fn task_add_without_a_note_goes_to_the_daily_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(
        &shell,
        cx,
        dir.path(),
        task_action("diária", None, None),
        false,
    );
    let daily: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name() != "a.md")
        .collect();
    assert_eq!(daily.len(), 1);
    let text = std::fs::read_to_string(daily[0].path()).unwrap();
    assert!(text.contains("- [ ] diária\n"), "{text}");
}

#[gpui_kit::test]
fn a_task_from_a_link_asks_first_and_declining_writes_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), task_action("x", None, None), true);
    assert!(has_dialog(cx));
    click(cx, "external-cancel");
    assert_eq!(content(&dir, "a.md"), "");
    let md: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
    assert_eq!(md.len(), 1, "a diária não foi criada");
    run(
        &shell,
        cx,
        dir.path(),
        task_action("x", Some("a"), None),
        true,
    );
    click(cx, "external-ok");
    assert_eq!(content(&dir, "a.md"), "- [ ] x\n");
}

#[gpui_kit::test]
fn a_multiline_task_text_becomes_one_line(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(
        &shell,
        cx,
        dir.path(),
        task_action("um\ndois", Some("a"), None),
        false,
    );
    assert_eq!(content(&dir, "a.md"), "- [ ] um dois\n");
}

#[gpui_kit::test]
fn task_add_on_an_open_note_shows_in_the_editor_and_is_saved(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "texto\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    run(
        &shell,
        cx,
        dir.path(),
        task_action("aberta", Some("a"), None),
        false,
    );
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    assert!(editor.read_with(cx, |e, _| e.text().ends_with("- [ ] aberta\n")));
    assert_eq!(content(&dir, "a.md"), "texto\n- [ ] aberta\n");
}

#[gpui_kit::test]
fn launching_with_a_run_request_opens_the_note_at_startup(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", "")]);
    let request = Request::Run(External {
        vault: dir.path().to_owned(),
        action: open_action("b", false),
        from_link: false,
    });
    let (shell, cx) = launch_request(cx, request);
    assert_eq!(tabs(&shell, cx), ["b.md"]);
}

fn standalone<'a>(
    cx: &'a mut TestAppContext,
    notes: &[(&str, &str)],
) -> (TempDir, Shell, &'a mut VisualTestContext) {
    let dir = vault(notes);
    let (shell, cx) = launch(cx, dir.path().join("a.md"));
    (dir, shell, cx)
}

#[gpui_kit::test]
fn a_file_outside_a_vault_writes_nothing_but_the_note(cx: &mut TestAppContext) {
    let (dir, shell, cx) = standalone(cx, &[("a.md", "")]);
    type_text(cx, "texto");
    keys(cx, "ctrl-s");
    cx.update(|_, cx| {
        let tracker = tracking::shared(cx);
        let started = tracker.update(cx, |tracker, cx| {
            tracker.start("tarefa".into(), None, &jiff::Zoned::now(), cx)
        });
        assert!(started.is_err());
        let timers = timers::shared(cx);
        timers.update(cx, |timers, cx| {
            timers.start(cx);
            timers.stop(cx);
        });
    });
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_vault(window, cx)
    });
    assert!(content(&dir, "a.md").contains("texto"));
    assert!(!dir.path().join(".scriba").exists());
}

#[gpui_kit::test]
fn a_standalone_note_still_feeds_the_task_scan(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = standalone(cx, &[("a.md", "- [ ] fazer\n")]);
    wait(cx, 5);
    let (ready, tasks) = cx.update(|_, cx| {
        let scan = vault_scan::shared(cx).read(cx);
        (scan.is_ready(), task_facts::tasks(scan).count())
    });
    assert!(ready);
    assert_eq!(tasks, 1);
}

#[gpui_kit::test]
fn a_standalone_note_sees_only_its_folder(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = standalone(cx, &[("a.md", ""), ("b.md", ""), ("sub/c.md", "")]);
    let (tree, indexed) = cx.update(|_, cx| {
        let shell = shell.read(cx);
        let tree: Vec<_> = shell
            .vault()
            .read(cx)
            .tree
            .iter()
            .map(|n| n.path.to_string())
            .collect();
        let indexed: Vec<_> = shell
            .index()
            .read(cx)
            .data()
            .files()
            .map(|p| p.to_string())
            .collect();
        (tree, indexed)
    });
    assert_eq!(tree, ["a.md", "b.md"]);
    assert!(
        indexed.iter().all(|path| !path.contains("sub")),
        "{indexed:?}"
    );
}

#[gpui_kit::test]
fn a_standalone_note_shows_its_folder_and_keeps_history_in_the_header(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = standalone(cx, &[("a.md", ""), ("b.md", "")]);
    assert!(cx.debug_bounds("tree-standalone-folder").is_some());
    assert!(
        cx.debug_bounds("header-favorite").is_none(),
        "sem favoritos"
    );
    let back = cx.debug_bounds("header-back").expect("voltar no cabeçalho");
    let header = cx.debug_bounds("pane-header").unwrap();
    assert!(header.contains(&back.center()));
    // O seletor de modo é o compacto do canvas do avulso.
    let mode = cx.debug_bounds("header-mode-live").unwrap();
    assert_eq!(mode.size.height, gpui_kit::px(18.));
}

#[gpui_kit::test]
fn a_standalone_note_has_no_right_panel(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = standalone(cx, &[("a.md", "")]);
    on_shell(&shell, cx, |shell, _, cx| shell.toggle_right_sidebar(cx));
    settle(cx);
    assert!(cx.debug_bounds("right-outline").is_none());
}

#[gpui_kit::test]
fn renaming_a_neighbour_updates_links_in_a_standalone_note(cx: &mut TestAppContext) {
    let (dir, shell, cx) = standalone(cx, &[("a.md", "[[b]]"), ("b.md", "")]);
    rename(&shell, cx, "b.md", "c", false);
    assert!(dir.path().join("c.md").exists());
    assert_eq!(content(&dir, "a.md"), "[[c]]");
}

#[gpui_kit::test]
fn a_standalone_note_refuses_the_daily_note(cx: &mut TestAppContext) {
    let (dir, shell, cx) = standalone(cx, &[("a.md", "")]);
    on_shell(&shell, cx, |shell, window, cx| {
        daily::open_today(shell, window, cx)
    });
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    assert!(cx.update(|window, cx| window.notifications(cx).len()) > 0);
}

#[gpui_kit::test]
fn a_standalone_note_keeps_the_last_vault(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = standalone(cx, &[("a.md", "")]);
    assert_eq!(
        cx.update(|_, cx| app::settings(cx).last_vault.clone()),
        None
    );
}

fn tracker_starts(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| {
        let tracker = tracking::shared(cx);
        tracker
            .update(cx, |t, cx| {
                t.start("tarefa".into(), None, &jiff::Zoned::now(), cx)
            })
            .is_ok()
    })
}

fn switch_mode(shell: &Shell, cx: &mut VisualTestContext, dir: &Path, mode: VaultMode) {
    let dir = dir.to_owned();
    on_shell(shell, cx, move |shell, window, cx| {
        shell.switch_vault(dir, mode, None, window, cx)
    });
    wait(cx, 5);
}

#[gpui_kit::test]
fn switching_a_standalone_folder_to_a_normal_vault_enables_tracking(cx: &mut TestAppContext) {
    let (dir, shell, cx) = standalone(cx, &[("a.md", ""), ("sub/t.md", "- [ ] fazer\n")]);
    assert!(!tracker_starts(cx));
    switch_mode(&shell, cx, dir.path(), VaultMode::Normal);
    assert!(tracker_starts(cx));
    let tasks = cx.update(|_, cx| task_facts::tasks(vault_scan::shared(cx).read(cx)).count());
    assert_eq!(tasks, 1);
}

#[gpui_kit::test]
fn switching_a_normal_vault_to_standalone_drops_tracking(cx: &mut TestAppContext) {
    let (dir, shell, cx) = standalone(cx, &[("a.md", "")]);
    switch_mode(&shell, cx, dir.path(), VaultMode::Normal);
    switch_mode(&shell, cx, dir.path(), VaultMode::Standalone);
    assert!(!tracker_starts(cx));
}

fn open_external_path(shell: &Shell, cx: &mut VisualTestContext, path: &Path) {
    let path = path.to_owned();
    on_shell(shell, cx, move |shell, window, cx| {
        shell.open_external(&path, window, cx)
    });
    wait(cx, 5);
}

fn notifications(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| window.notifications(cx).len())
}

fn root_of(shell: &Shell, cx: &mut VisualTestContext) -> Option<PathBuf> {
    shell.read_with(cx, |shell, cx| {
        shell
            .vault()
            .read(cx)
            .fs
            .as_ref()
            .map(|fs| canonical(fs.root()))
    })
}

/// A mesma pasta escrita de um jeito só: no Windows a pasta temporária pode vir
/// curta (`RUNNER~1`) e o app guarda a forma longa.
fn canonical(path: &Path) -> PathBuf {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let text = full.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => full,
    }
}

fn root_name(shell: &Shell, cx: &mut VisualTestContext) -> Option<String> {
    root_of(shell, cx).and_then(|root| Some(root.file_name()?.to_string_lossy().into_owned()))
}

fn recent(cx: &mut VisualTestContext) -> Vec<PathBuf> {
    cx.update(|_, cx| app::settings(cx).recent_vaults.clone())
}

#[gpui_kit::test]
fn a1_a_file_in_the_open_vault_opens_one_tab_even_when_asked_twice(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("sub/b.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_external_path(&shell, cx, &dir.path().join("sub/b.md"));
    open_external_path(&shell, cx, &dir.path().join("a.md"));
    open_external_path(&shell, cx, &dir.path().join("sub/b.md"));
    assert_eq!(tabs(&shell, cx), ["sub/b.md", "a.md"]);
    assert_eq!(active(&shell, cx).as_deref(), Some("sub/b.md"));
}

#[gpui_kit::test]
fn a2_a_file_in_a_known_vault_switches_with_that_vault_session(cx: &mut TestAppContext) {
    let known = vault(&[("x.md", ""), ("y.md", ""), ("z.md", "")]);
    let other = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), known.path());
    open_note(&shell, cx, "x.md");
    open_note(&shell, cx, "y.md");
    open_external_path(&shell, cx, other.path());
    assert_eq!(tabs(&shell, cx), Vec::<String>::new());
    open_external_path(&shell, cx, &known.path().join("z.md"));
    assert_eq!(root_of(&shell, cx), root_of_path(known.path()));
    assert_eq!(tabs(&shell, cx), ["x.md", "y.md", "z.md"]);
    assert_eq!(active(&shell, cx).as_deref(), Some("z.md"));
}

fn root_of_path(path: &Path) -> Option<PathBuf> {
    scriba_app::workspace::fs::VaultFs::open(path)
        .ok()
        .map(|fs| canonical(fs.root()))
}

#[gpui_kit::test]
fn a3_a_file_under_a_scriba_folder_opens_it_as_a_vault_and_remembers_it(cx: &mut TestAppContext) {
    let marked = vault(&[("n/deep.md", ""), (".scriba/config.json", "{}")]);
    let other = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), other.path());
    let marked_root = root_of_path(marked.path());
    assert!(!recent(cx).iter().any(|r| root_of_path(r) == marked_root));
    open_external_path(&shell, cx, &marked.path().join("n/deep.md"));
    assert_eq!(root_of(&shell, cx), marked_root);
    assert_eq!(tabs(&shell, cx), ["n/deep.md"]);
    assert!(recent(cx).iter().any(|r| root_of_path(r) == marked_root));
}

#[gpui_kit::test]
fn a5_a_file_outside_any_vault_opens_standalone(cx: &mut TestAppContext) {
    let loose = vault(&[("solta.md", ""), ("sub/fundo.md", "")]);
    let other = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), other.path());
    open_external_path(&shell, cx, &loose.path().join("solta.md"));
    assert_eq!(root_of(&shell, cx), root_of_path(loose.path()));
    assert_eq!(tabs(&shell, cx), ["solta.md"]);
    let standalone = shell.read_with(cx, |shell, cx| shell.vault().read(cx).mode.is_standalone());
    assert!(standalone);
    assert!(!loose.path().join(".scriba").exists());
    assert!(
        !recent(cx)
            .iter()
            .any(|r| root_of_path(r) == root_of_path(loose.path()))
    );
}

#[gpui_kit::test]
fn a8_cancelling_the_unsaved_dialog_keeps_everything_and_drops_the_request(
    cx: &mut TestAppContext,
) {
    let here = vault(&[("a.md", "a")]);
    let there = vault(&[("b.md", "b")]);
    let (shell, cx) = open(cx, manual_save(), here.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "mais");
    open_external_path(&shell, cx, &there.path().join("b.md"));
    assert!(has_dialog(cx));
    click(cx, "cancel");
    assert!(!has_dialog(cx));
    assert_eq!(root_of(&shell, cx), root_of_path(here.path()));
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    assert_eq!(content(&here, "a.md"), "a");
    wait(cx, 5);
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    assert_eq!(root_name(&shell, cx), root_name_of(here.path()));
}

fn root_name_of(path: &Path) -> Option<String> {
    root_of_path(path).and_then(|root| Some(root.file_name()?.to_string_lossy().into_owned()))
}

#[gpui_kit::test]
fn a10_a_missing_path_and_a_non_utf8_file_only_warn(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    std::fs::write(dir.path().join("ruim.md"), [0xff, 0xfe, 0xfd]).unwrap();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    request(&shell, cx, dir.path().join("nao-existe.md"));
    assert_eq!(notifications(cx), 1);
    request(&shell, cx, dir.path().join("ruim.md"));
    assert_eq!(notifications(cx), 2);
    assert!(tabs(&shell, cx).is_empty());
    assert_eq!(root_of(&shell, cx), root_of_path(dir.path()));
}

fn request(shell: &Shell, cx: &mut VisualTestContext, path: PathBuf) {
    on_shell(shell, cx, move |shell, window, cx| {
        shell.open_external(&path, window, cx)
    });
}

fn obsidian_folder() -> TempDir {
    vault(&[("n/deep.md", ""), (".obsidian/app.json", "{\"a\":1}")])
}

fn standalone_folders(cx: &mut VisualTestContext) -> Vec<PathBuf> {
    cx.update(|_, cx| app::settings(cx).standalone_folders.clone())
}

fn is_standalone(shell: &Shell, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |shell, cx| shell.vault().read(cx).mode.is_standalone())
}

fn assert_obsidian_intact(dir: &TempDir) {
    assert_eq!(content(dir, ".obsidian/app.json"), "{\"a\":1}");
    assert_eq!(
        std::fs::read_dir(dir.path().join(".obsidian"))
            .unwrap()
            .count(),
        1
    );
}

#[gpui_kit::test]
fn a4_the_first_opening_asks_and_escape_records_nothing(cx: &mut TestAppContext) {
    let obsidian = obsidian_folder();
    let other = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), other.path());
    open_external_path(&shell, cx, &obsidian.path().join("n/deep.md"));
    assert!(has_dialog(cx));
    assert!(cx.debug_bounds("obsidian-note").is_some());
    assert!(cx.debug_bounds("obsidian-vault").is_some());
    keys(cx, "escape");
    assert!(!has_dialog(cx));
    assert!(standalone_folders(cx).is_empty());
    assert!(
        recent(cx)
            .iter()
            .all(|r| root_of_path(r) != root_of_path(obsidian.path()))
    );
    assert_eq!(root_of(&shell, cx), root_of_path(other.path()));
    assert_obsidian_intact(&obsidian);
}

#[gpui_kit::test]
fn a4_only_this_note_opens_restricted_and_is_not_asked_again(cx: &mut TestAppContext) {
    let obsidian = obsidian_folder();
    let other = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), other.path());
    let file = obsidian.path().join("n/deep.md");
    open_external_path(&shell, cx, &file);
    click(cx, "obsidian-note");
    assert!(is_standalone(&shell, cx));
    assert_eq!(standalone_folders(cx).len(), 1);
    open_external_path(&shell, cx, other.path());
    open_external_path(&shell, cx, &file);
    assert!(!has_dialog(cx));
    assert!(is_standalone(&shell, cx));
    assert_eq!(standalone_folders(cx).len(), 1);
    assert_obsidian_intact(&obsidian);
}

#[gpui_kit::test]
fn a4_the_whole_vault_enters_the_recents_and_the_next_opening_is_a2(cx: &mut TestAppContext) {
    let obsidian = obsidian_folder();
    let other = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), other.path());
    let file = obsidian.path().join("n/deep.md");
    open_external_path(&shell, cx, &file);
    click(cx, "obsidian-vault");
    assert!(!is_standalone(&shell, cx));
    assert_eq!(tabs(&shell, cx), ["n/deep.md"]);
    assert!(
        recent(cx)
            .iter()
            .any(|r| root_of_path(r) == root_of_path(obsidian.path()))
    );
    assert!(standalone_folders(cx).is_empty());
    open_external_path(&shell, cx, other.path());
    open_external_path(&shell, cx, &file);
    assert!(!has_dialog(cx));
    assert_eq!(root_of(&shell, cx), root_of_path(obsidian.path()));
    assert_obsidian_intact(&obsidian);
}

#[gpui_kit::test]
fn a4_with_a_dirty_tab_the_unsaved_dialog_stays_and_the_choice_is_recorded_after(
    cx: &mut TestAppContext,
) {
    for button in ["obsidian-note", "obsidian-vault"] {
        let obsidian = obsidian_folder();
        let here = vault(&[("a.md", "a")]);
        let (shell, cx) = open(cx, manual_save(), here.path());
        open_note(&shell, cx, "a.md");
        type_text(cx, "mais");
        open_external_path(&shell, cx, &obsidian.path().join("n/deep.md"));
        click(cx, button);
        assert!(has_dialog(cx));
        assert!(cx.debug_bounds("discard").is_some());
        assert!(standalone_folders(cx).is_empty());
        click(cx, "discard");
        assert!(!has_dialog(cx));
        assert_ne!(root_of(&shell, cx), root_of_path(here.path()));
        assert_eq!(
            standalone_folders(cx).len(),
            usize::from(button == "obsidian-note")
        );
    }
}

fn open_two_tabs_then_standalone(
    cx: &mut TestAppContext,
) -> (TempDir, TempDir, Shell, &mut VisualTestContext) {
    let here = vault(&[("a.md", "a"), ("b.md", "b")]);
    let loose = vault(&[("solta.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), here.path());
    open_note(&shell, cx, "a.md");
    open_note(&shell, cx, "b.md");
    open_external_path(&shell, cx, &loose.path().join("solta.md"));
    (here, loose, shell, cx)
}

#[gpui_kit::test]
fn back_to_the_vault_reopens_it_with_its_two_tabs(cx: &mut TestAppContext) {
    let (here, _loose, shell, cx) = open_two_tabs_then_standalone(cx);
    assert_eq!(tabs(&shell, cx), ["solta.md"]);
    assert!(cx.debug_bounds("back-to-vault").is_some());
    click(cx, "back-to-vault");
    assert_eq!(root_of(&shell, cx), root_of_path(here.path()));
    assert_eq!(tabs(&shell, cx), ["a.md", "b.md"]);
    assert!(cx.debug_bounds("back-to-vault").is_none());
}

#[gpui_kit::test]
fn the_back_command_is_in_the_palette_and_returns(cx: &mut TestAppContext) {
    let (here, _loose, shell, cx) = open_two_tabs_then_standalone(cx);
    run_from_palette(cx, "cmd.vault_back");
    assert_eq!(root_of(&shell, cx), root_of_path(here.path()));
    assert_eq!(tabs(&shell, cx), ["a.md", "b.md"]);
}

#[gpui_kit::test]
fn without_a_vault_before_there_is_no_back_button(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = standalone(cx, &[("a.md", "")]);
    assert!(cx.debug_bounds("back-to-vault").is_none());
}
