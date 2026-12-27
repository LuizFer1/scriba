//! O Git no app, com repositórios numa pasta temporária: um servidor vazio e
//! dois computadores, "a", o do app, e "b". O `git` não lê a configuração da
//! máquina.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{TestAppContext, VisualTestContext};
use jiff::Zoned;
use scriba_app::plugins::{turn_off, turn_on};
use scriba_app::settings::Settings;
use scriba_app::views::host;
use scriba_app::workspace::Workspace;
use scriba_core::vault::vault_key;
use scriba_features::time::Stamp;
use scriba_features::time::timelog::{RunningSession, append_session};
use scriba_plugin_git::{Git, GitService, Limits, Mode, Repository, testing as git_testing};
use scriba_plugin_tracking::tracking;
use scriba_shell::testing::{self, *};
use serde_json::json;
use tempfile::TempDir;

struct Rig<'a> {
    root: TempDir,
    shell: Shell,
    cx: &'a mut VisualTestContext,
}

fn shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Default::default());
    settle(cx);
}

fn write(folder: &Path, path: &str, text: &str) {
    let path = folder.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn run(git: &Git, args: &[&str]) -> String {
    let output = git.run(args, Limits::LOCAL).unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn server(root: &Path) -> Git {
    git_testing::isolated(&root.join("servidor.git"), root)
}

/// Um vault com repositório, ligado ao servidor.
fn computer(root: &Path, name: &str) -> Git {
    let vault = root.join(name);
    fs::create_dir_all(&vault).unwrap();
    let git = git_testing::isolated(&vault, root);
    run(&git, &["init", "--quiet", "-b", "main"]);
    run(&git, &["config", "core.autocrlf", "false"]);
    git.set_identity("Ana", "ana@exemplo.org").unwrap();
    git.set_remote(root.join("servidor.git").to_str().unwrap())
        .unwrap();
    git
}

fn other(root: &Path) -> Git {
    git_testing::isolated(&root.join("b"), root)
}

fn send(git: &Git) {
    git.sync(Mode::Asked, &mut |_| {}).unwrap();
}

/// A pasta temporária com o servidor e os dois computadores, já com `notes`.
fn repositories(notes: &[(&str, &str)]) -> TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("servidor.git")).unwrap();
    let bare = ["init", "--quiet", "--bare", "-b", "main"];
    run(&server(root.path()), &bare);
    let a = computer(root.path(), "a");
    for (path, text) in notes {
        write(&a.root, path, text);
    }
    send(&a);
    send(&computer(root.path(), "b"));
    root
}

/// As configurações com o plugin ligado e `vaults` autorizados.
fn settings(vaults: &[PathBuf], auto: Option<u32>) -> Settings {
    let keys: Vec<String> = vaults
        .iter()
        .map(|vault| vault_key(vault).unwrap())
        .collect();
    let auto: serde_json::Map<String, serde_json::Value> = keys
        .iter()
        .filter_map(|key| Some((key.clone(), json!(auto?))))
        .collect();
    let mut settings = Settings {
        plugins: [("git".to_owned(), true)].into(),
        ..pt_br_settings()
    };
    settings
        .unknown
        .insert("git".to_owned(), json!({ "vaults": keys, "auto": auto }));
    settings
}

/// A janela num vault sem repositório, de onde os testes passam ao deles.
fn window(cx: &mut TestAppContext, settings: Settings) -> (Shell, &mut VisualTestContext) {
    // O vault de partida vive até o fim do processo do teste.
    let start = tempfile::tempdir().unwrap().keep();
    testing::open(cx, scriba_app::init, settings, &start)
}

fn open_folder(shell: &Shell, cx: &mut VisualTestContext, folder: &Path) {
    let folder = folder.to_owned();
    on_shell(shell, cx, |shell, window, cx| {
        shell.open_external(&folder, window, cx)
    });
}

/// A janela em "a", autorizado, com o `git` isolado.
fn rig<'a>(cx: &'a mut TestAppContext, notes: &[(&str, &str)]) -> Rig<'a> {
    let root = repositories(notes);
    let vault = root.path().join("a");
    let (shell, cx) = window(cx, settings(std::slice::from_ref(&vault), None));
    let scratch = root.path().to_owned();
    cx.update(|_, cx| {
        let find = move |vault: &Path| git_testing::isolated(vault, &scratch).locate();
        scriba_plugin_git::install_git(Arc::new(find), cx);
    });
    open_folder(&shell, cx, &vault);
    Rig { root, shell, cx }
}

/// Pede a sincronização sem deixar o resto rodar: o que vier antes do próximo
/// `settle` acontece com ela em curso.
fn ask_sync(shell: &Shell, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell: &mut Workspace, cx| {
            scriba_plugin_git::sync(shell, Mode::Asked, window, cx)
        })
    });
}

fn sync_alone(shell: &Shell, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell: &mut Workspace, cx| {
            scriba_plugin_git::sync(shell, Mode::Automatic, window, cx)
        })
    });
}

fn service<R>(cx: &mut VisualTestContext, read: impl FnOnce(&GitService) -> R) -> R {
    cx.update(|_, cx| {
        let service = scriba_plugin_git::shared(cx);
        read(service.read(cx))
    })
}

fn repository(cx: &mut VisualTestContext) -> Repository {
    service(cx, |service| service.repository().clone())
}

/// Quantas mudanças e quantas notas guardadas por enviar o estado mostra.
fn pending(cx: &mut VisualTestContext) -> (usize, usize) {
    match repository(cx) {
        Repository::Ready(status) => (status.changes.len(), status.unsent.len()),
        other => panic!("sem estado: {other:?}"),
    }
}

fn head(git: &Git) -> String {
    run(git, &["rev-parse", "HEAD"])
}

/// O texto de cada nota na raiz do vault.
fn notes(vault: &Path) -> Vec<String> {
    fs::read_dir(vault)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| fs::read_to_string(path).unwrap())
        .collect()
}

/// Um `git` de mentira que só anota como foi chamado.
fn recording_program(folder: &Path, log: &Path) -> PathBuf {
    let log = log.display();
    #[cfg(windows)]
    let (name, script) = (
        "falso.cmd",
        format!("@echo off\r\necho %*>>\"{log}\"\r\necho git version 2.50.0\r\n"),
    );
    #[cfg(unix)]
    let (name, script) = (
        "falso",
        format!("#!/bin/sh\necho \"$@\" >> '{log}'\necho 'git version 2.50.0'\n"),
    );
    let path = folder.join(name);
    fs::write(&path, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

#[gpui_kit::test]
fn an_unauthorized_repository_never_runs_git(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    fs::create_dir(dir.path().join(".git")).unwrap();
    let tools = tempfile::tempdir().unwrap();
    let log = tools.path().join("chamadas");
    let program = recording_program(tools.path(), &log);
    let mut settings = settings(&[], None);
    // Escolher sozinho não autoriza.
    let key = vault_key(dir.path()).unwrap();
    settings.unknown.insert(
        "git".to_owned(),
        json!({ "auto": { &key: 5 }, "on_open": [key] }),
    );
    let (shell, cx) = window(cx, settings);
    cx.update(|_, cx| {
        let find = move |vault: &Path| git_testing::with_program(program.clone(), vault).locate();
        scriba_plugin_git::install_git(Arc::new(find), cx);
    });
    open_folder(&shell, cx, dir.path());
    open_note(&shell, cx, "a.md");
    for command in ["cmd.git_sync", "cmd.git_panel", "cmd.git_diff"] {
        run_from_palette(cx, command);
    }
    type_text(cx, "mais ");
    let later = Zoned::now()
        .checked_add(jiff::Span::new().hours(1))
        .unwrap();
    cx.update(|_, cx| host::set_clock(cx, move || later.clone()));
    wait(cx, 10);

    assert_eq!(repository(cx), Repository::Unauthorized);
    assert!(!log.exists());

    cx.update(|_, cx| scriba_plugin_git::authorize(true, cx));
    settle(cx);
    assert!(fs::read_to_string(&log).unwrap().contains("--version"));
}

#[gpui_kit::test]
fn received_notes_reach_a_clean_tab(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    open_note(&shell, cx, "a.md");
    write(&other(rig.root.path()).root, "a.md", "um\nde lá\n");
    send(&other(rig.root.path()));

    run_from_palette(cx, "cmd.git_sync");

    let text = cx.update(|_, cx| shell.read(cx).active_text().map(str::to_owned));
    assert_eq!(text.as_deref(), Some("um\nde lá\n"));
    assert_eq!(notes(&rig.root.path().join("a")), ["um\nde lá\n"]);
    assert_eq!(service(cx, |service| service.stop().cloned()), None);
}

#[gpui_kit::test]
fn typing_during_a_sync_loses_no_text(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    open_note(&shell, cx, "a.md");
    write(&other(rig.root.path()).root, "a.md", "um\nde lá\n");
    send(&other(rig.root.path()));

    ask_sync(&shell, cx);
    // Um segundo pedido com a sincronização em curso é ignorado.
    ask_sync(&shell, cx);
    cx.update(|_, cx| {
        let editor = shell.read(cx).active_editor(cx).unwrap();
        editor.update(cx, |editor, cx| editor.insert_permanent(0, "daqui\n", cx));
    });
    assert!(service(cx, GitService::is_syncing));
    assert_eq!(fs::read_to_string(vault.join("a.md")).unwrap(), "um\n");
    settle(cx);

    assert!(!service(cx, GitService::is_syncing));
    let mut found = notes(&vault);
    found.sort();
    assert_eq!(found, ["daqui\num\n", "um\nde lá\n"]);
}

#[gpui_kit::test]
fn switching_vaults_midway_finishes_the_first_one(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let b = other(rig.root.path());
    write(&b.root, "novo.md", "de lá\n");
    send(&b);
    write(&vault, "meu.md", "daqui\n");
    let elsewhere = testing::vault(&[("c.md", "c\n")]);

    ask_sync(&shell, cx);
    open_folder(&shell, cx, elsewhere.path());

    assert_eq!(repository(cx), Repository::Missing);
    assert!(!service(cx, GitService::is_syncing));
    assert_eq!(service(cx, GitService::step), None);
    assert_eq!(notes(elsewhere.path()), ["c\n"]);
    assert_eq!(
        fs::read_to_string(vault.join("novo.md")).unwrap(),
        "de lá\n"
    );
    assert_eq!(
        head(&server(rig.root.path())),
        head(&git_testing::isolated(&vault, rig.root.path()))
    );

    open_folder(&shell, cx, &vault);
    assert_eq!(pending(cx), (0, 0));
}

#[gpui_kit::test]
fn turning_the_plugin_off_midway_sends_nothing(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let a = git_testing::isolated(&vault, rig.root.path());
    let (before, remote) = (head(&a), head(&server(rig.root.path())));
    write(&vault, "meu.md", "daqui\n");

    ask_sync(&shell, cx);
    cx.update(|_, cx| turn_off(cx, "git"));
    settle(cx);

    // Guardou aqui, e a rede foi largada.
    assert_ne!(head(&a), before);
    assert_eq!(head(&server(rig.root.path())), remote);
    assert_eq!(repository(cx), Repository::Unknown);
    assert!(!service(cx, GitService::is_syncing));

    cx.update(|_, cx| drop(turn_on(cx, "git")));
    settle(cx);
    assert_eq!(pending(cx), (0, 1));
}

#[gpui_kit::test]
fn received_settings_apply_at_once_and_survive_the_next_save(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n"), ("b.md", "dois\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let b = other(rig.root.path());
    write(&b.root, ".scriba/favorites.json", r#"{"notes":["a.md"]}"#);
    write(
        &b.root,
        ".scriba/config.json",
        r#"{"daily_folder":"Diário"}"#,
    );
    write(
        &b.root,
        ".scriba/types.json",
        r#"{"types":{"prazo":"date"}}"#,
    );
    let at = |time: &str| Stamp::from_zoned(&time.parse().unwrap());
    let start = at("2026-03-12T10:00:00+00:00[UTC]");
    let session = RunningSession::start(start, Some("t1".to_owned()));
    append_session(
        &b.root,
        &session.close(at("2026-03-12T11:00:00+00:00[UTC]")),
    )
    .unwrap();
    send(&b);

    run_from_palette(cx, "cmd.git_sync");

    cx.update(|_, cx| {
        let store = shell.read(cx).store().read(cx);
        assert_eq!(store.favorites(), [vault_path("a.md")]);
        assert_eq!(store.config().daily_folder, "Diário");
        assert!(store.type_of("prazo").is_some());
        assert_eq!(tracking::shared(cx).read(cx).total("t1"), 3600);
    });
    on_shell(&shell, cx, |shell, _, cx| {
        shell.store().update(cx, |store, cx| {
            store.toggle_favorite(&vault_path("b.md"), cx);
            store.update_config(|config| config.templates_folder = "Modelos".to_owned(), cx);
        });
    });
    let saved = |name: &str| fs::read_to_string(vault.join(".scriba").join(name)).unwrap();
    assert!(saved("favorites.json").contains("a.md"));
    assert!(saved("favorites.json").contains("b.md"));
    assert!(saved("config.json").contains("Diário"));
    assert!(saved("config.json").contains("Modelos"));
}

#[gpui_kit::test]
fn switching_tabs_leaves_nothing_to_send(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n"), ("b.md", "dois\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let a = git_testing::isolated(&rig.root.path().join("a"), rig.root.path());
    open_note(&shell, cx, "a.md");
    run_from_palette(cx, "cmd.git_sync");
    let before = head(&a);

    open_note(&shell, cx, "b.md");
    open_note(&shell, cx, "a.md");
    wait(cx, 3);
    run_from_palette(cx, "cmd.git_sync");
    wait(cx, 3);

    assert!(a.root.join(".scriba/session.json").is_file());
    assert_eq!(head(&a), before);
    assert_eq!(pending(cx), (0, 0));
}

#[gpui_kit::test]
fn a_saved_note_is_read_again_two_seconds_later(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    assert_eq!(pending(cx), (0, 0));
    open_note(&shell, cx, "a.md");
    type_text(cx, "mais ");
    // O salvamento automático, o índice e a espera.
    wait(cx, 1);
    wait(cx, 3);
    assert_eq!(pending(cx), (1, 0));
}

#[gpui_kit::test]
fn the_vault_syncs_by_itself_when_nobody_is_typing(cx: &mut TestAppContext) {
    let root = repositories(&[("a.md", "um\n")]);
    let vault = root.path().join("a");
    let (shell, cx) = window(cx, settings(std::slice::from_ref(&vault), Some(5)));
    let scratch = root.path().to_owned();
    let start = Zoned::now();
    let clock = |cx: &mut VisualTestContext, seconds: i64| {
        let now = start
            .checked_add(jiff::Span::new().seconds(seconds))
            .unwrap();
        cx.update(|_, cx| host::set_clock(cx, move || now.clone()));
    };
    clock(cx, 0);
    cx.update(|_, cx| {
        let find = move |vault: &Path| git_testing::isolated(vault, &scratch).locate();
        scriba_plugin_git::install_git(Arc::new(find), cx);
    });
    open_folder(&shell, cx, &vault);
    write(&vault, "meu.md", "daqui\n");
    let remote = head(&server(root.path()));

    clock(cx, 299);
    wait(cx, 5);
    assert_eq!(head(&server(root.path())), remote);

    // Passou o intervalo, mas acabou de escrever.
    clock(cx, 290);
    open_note(&shell, cx, "a.md");
    type_text(cx, "x");
    clock(cx, 310);
    wait(cx, 5);
    assert_eq!(head(&server(root.path())), remote);

    clock(cx, 330);
    wait(cx, 5);
    assert_ne!(head(&server(root.path())), remote);
}

#[gpui_kit::test]
fn closing_the_app_waits_for_the_sync(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    write(&rig.root.path().join("a"), "meu.md", "daqui\n");
    let remote = head(&server(rig.root.path()));

    ask_sync(&shell, cx);
    // Não fecha já: fecha quando a sincronização acabar.
    assert!(!cx.simulate_close());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    assert!(cx.windows().is_empty());
    assert_ne!(head(&server(rig.root.path())), remote);
}

#[path = "git/diff.rs"]
mod diff;
#[path = "git/panel.rs"]
mod panel;
#[path = "git/questions.rs"]
mod questions;
#[path = "git/settings.rs"]
mod settings_page;
