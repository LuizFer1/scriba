//! A janela principal numa tela de mentira, sobre um vault temporário.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use scriba_app::app::{self, Launch};
use scriba_app::commands::shell::Commands;
use scriba_app::i18n::{Lang, t_in};
use scriba_app::settings::Settings;
use scriba_app::workspace::Workspace;
use scriba_app::workspace::note_view::NoteMode;
use scriba_app::workspace::panels::{Placement, ViewRegistry};
use tempfile::TempDir;

type Shell = Entity<Workspace>;

fn settle(cx: &mut VisualTestContext) {
    // Alguns passos se encadeiam: diálogo, foco adiado, comando adiado.
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.run_until_parked();
}

fn keys(cx: &mut VisualTestContext, keystrokes: &str) {
    cx.simulate_keystrokes(keystrokes);
    settle(cx);
}

fn type_text(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

fn wait(cx: &mut VisualTestContext, seconds: u64) {
    cx.executor().advance_clock(Duration::from_secs(seconds));
    settle(cx);
}

fn vault(notes: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in notes {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    dir
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
) -> (Shell, &'a mut VisualTestContext) {
    // O vigia de arquivos avisa de outra thread.
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(cx, settings, None);
    });
    let slot: Rc<RefCell<Option<Shell>>> = Rc::default();
    let out = slot.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *out.borrow_mut() = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    let shell = slot.borrow().clone().unwrap();
    let folder = folder.to_owned();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&folder, window, cx));
    });
    settle(cx);
    (shell, cx)
}

/// A janela como o aplicativo a abre, com o que veio da linha de comando.
fn launch(cx: &mut TestAppContext, path: PathBuf) -> (Shell, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(cx, Settings::default(), None);
    });
    let slot: Rc<RefCell<Option<Shell>>> = Rc::default();
    let out = slot.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let launch = Launch { path: Some(path) };
        let workspace = cx.new(|cx| Workspace::launch(launch, window, cx));
        *out.borrow_mut() = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    settle(cx);
    let shell = slot.borrow().clone().unwrap();
    (shell, cx)
}

fn open_note(shell: &Shell, cx: &mut VisualTestContext, path: &str) {
    let path = scriba_core::vault::VaultPath::new(path).unwrap();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(cx);
}

fn refresh(shell: &Shell, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.refresh_from_disk(window, cx));
    });
    settle(cx);
}

fn tabs(shell: &Shell, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |shell, _| {
        shell
            .open_notes()
            .iter()
            .map(|path| path.as_str().to_owned())
            .collect()
    })
}

fn active(shell: &Shell, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |shell, _| {
        shell.active_path().map(|path| path.as_str().to_owned())
    })
}

fn has_dialog(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_dialog(cx))
}

fn content(dir: &TempDir, path: &str) -> String {
    std::fs::read_to_string(dir.path().join(path)).unwrap()
}

fn manual_save() -> Settings {
    Settings {
        autosave: false,
        ..Settings::default()
    }
}

#[gpui_kit::test]
fn tabs_open_cycle_and_close_from_the_keyboard(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "a"), ("p/b.md", "b")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    open_note(&shell, cx, "p/b.md");
    // Abrir de novo só ativa a aba.
    open_note(&shell, cx, "a.md");
    assert_eq!(tabs(&shell, cx), ["a.md", "p/b.md"]);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));

    keys(cx, "ctrl-tab");
    assert_eq!(active(&shell, cx).as_deref(), Some("p/b.md"));
    keys(cx, "ctrl-w");
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    keys(cx, "ctrl-w");
    assert!(tabs(&shell, cx).is_empty());
}

#[gpui_kit::test]
fn typing_is_saved_after_a_pause_and_other_files_are_left_alone(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\r\ndois\r\n"), ("b.md", "intacta\r\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "b.md");
    open_note(&shell, cx, "a.md");

    type_text(cx, "x");
    assert_eq!(
        content(&dir, "a.md"),
        "um\r\ndois\r\n",
        "ainda não passou o tempo"
    );
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "xum\r\ndois\r\n", "CRLF é mantido");
    assert_eq!(content(&dir, "b.md"), "intacta\r\n");
}

#[gpui_kit::test]
fn closing_a_tab_saves_what_was_just_typed(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "rápido");
    keys(cx, "ctrl-w");
    assert_eq!(content(&dir, "a.md"), "rápido");
    assert!(!has_dialog(cx));
}

#[gpui_kit::test]
fn in_manual_mode_closing_asks_and_ctrl_s_saves(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "um");
    wait(cx, 5);
    assert_eq!(content(&dir, "a.md"), "");

    keys(cx, "ctrl-w");
    assert!(has_dialog(cx), "fechar sem gravar pergunta");
    keys(cx, "escape");
    assert!(!has_dialog(cx));
    assert_eq!(tabs(&shell, cx), ["a.md"], "desistir mantém a aba");

    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-s");
    assert_eq!(content(&dir, "a.md"), "um");
    keys(cx, "ctrl-w");
    assert!(tabs(&shell, cx).is_empty());
}

#[gpui_kit::test]
fn an_external_change_reloads_an_unmodified_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "antes")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    std::fs::write(dir.path().join("a.md"), "depois, bem maior").unwrap();
    refresh(&shell, cx);

    // A aba mostra o disco: digitar parte dele.
    type_text(cx, "!");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "!depois, bem maior");
}

#[gpui_kit::test]
fn a_conflicting_change_keeps_the_local_text_in_a_copy(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "base")]);
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "local ");
    std::fs::write(dir.path().join("a.md"), "do disco, outro").unwrap();
    refresh(&shell, cx);

    assert_eq!(content(&dir, "a.md"), "do disco, outro", "o disco vence");
    let copies: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.file_name().unwrap() != "a.md")
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), "local base");
}

#[gpui_kit::test]
fn a_removed_note_closes_its_tab_and_keeps_unsaved_text(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", "")]);
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, "b.md");
    open_note(&shell, cx, "a.md");
    type_text(cx, "só aqui");
    std::fs::remove_file(dir.path().join("a.md")).unwrap();
    std::fs::remove_file(dir.path().join("b.md")).unwrap();
    refresh(&shell, cx);

    assert!(tabs(&shell, cx).is_empty());
    let left: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert_eq!(left, ["só aqui"]);
}

#[gpui_kit::test]
fn a_new_note_is_named_in_a_dialog(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-n");
    assert!(has_dialog(cx));
    // O nome sugerido vem selecionado: digitar o substitui.
    type_text(cx, "Plano");
    keys(cx, "enter");

    assert!(!has_dialog(cx));
    assert!(dir.path().join("Plano.md").is_file());
    assert_eq!(active(&shell, cx).as_deref(), Some("Plano.md"));
    // E o foco está na nota.
    type_text(cx, "oi");
    wait(cx, 2);
    assert_eq!(content(&dir, "Plano.md"), "oi");
}

#[gpui_kit::test]
fn the_command_palette_runs_the_chosen_command(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-p");
    assert!(has_dialog(cx));
    // O título do comando de fechar a aba, no idioma em uso.
    type_text(cx, &scriba_app::i18n::t("cmd.tab_close"));
    keys(cx, "enter");
    assert!(!has_dialog(cx));
    assert!(tabs(&shell, cx).is_empty());

    keys(cx, "ctrl-o");
    type_text(cx, "b");
    keys(cx, "enter");
    assert_eq!(tabs(&shell, cx), ["b.md"]);
}

#[gpui_kit::test]
fn the_split_moves_the_active_tab_to_the_right(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    open_note(&shell, cx, "b.md");
    keys(cx, "ctrl-\\");
    assert_eq!(tabs(&shell, cx), ["a.md", "b.md"]);
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    // Ctrl+Tab fica no painel em foco, que só tem uma aba.
    keys(cx, "ctrl-tab");
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    keys(cx, "ctrl-w");
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
}

#[gpui_kit::test]
fn open_tabs_come_back_with_the_vault(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("p/b.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    open_note(&shell, cx, "p/b.md");
    open_note(&shell, cx, "a.md");
    // Trocar para outra pasta e voltar.
    let other = vault(&[]);
    for folder in [other.path(), dir.path()] {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_external(folder, window, cx));
        });
        settle(cx);
    }
    assert_eq!(tabs(&shell, cx), ["a.md", "p/b.md"]);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
}

#[gpui_kit::test]
fn renaming_moves_the_file_and_the_open_tab_follows(cx: &mut TestAppContext) {
    let dir = vault(&[("p/velho.md", "x")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "p/velho.md");
    keys(cx, "f2");
    assert!(has_dialog(cx));
    type_text(cx, "novo");
    keys(cx, "enter");

    assert!(!has_dialog(cx));
    assert!(!dir.path().join("p/velho.md").exists());
    assert_eq!(content(&dir, "p/novo.md"), "x");
    assert_eq!(tabs(&shell, cx), ["p/novo.md"]);
    // A gravação seguinte vai para o arquivo novo, sem recriar o antigo.
    open_note(&shell, cx, "p/novo.md");
    type_text(cx, "y");
    wait(cx, 2);
    assert_eq!(content(&dir, "p/novo.md"), "yx");
    assert!(!dir.path().join("p/velho.md").exists());
}

#[gpui_kit::test]
fn a_configured_shortcut_replaces_the_default(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let mut settings = Settings::default();
    settings
        .keybindings
        .insert("tab.close".into(), "ctrl-k".into());
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-w");
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    keys(cx, "ctrl-k");
    assert!(tabs(&shell, cx).is_empty());
}

#[gpui_kit::test]
fn launching_with_a_note_opens_its_folder(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", "")]);
    let (shell, cx) = launch(cx, dir.path().join("b.md"));
    assert_eq!(tabs(&shell, cx), ["b.md"]);
}

#[gpui_kit::test]
fn launching_with_a_missing_path_says_so(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (shell, cx) = launch(cx, dir.path().join("nada.md"));
    assert!(tabs(&shell, cx).is_empty());
    let shown = cx.update(|window, cx| window.notifications(cx).len());
    assert_eq!(shown, 1);
}

#[gpui_kit::test]
fn every_command_view_and_mode_has_a_title_in_both_languages(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(cx, Settings::default(), None);
        let mut titles: Vec<&str> = cx
            .global::<Commands>()
            .registry
            .iter()
            .map(|command| command.title_key)
            .collect();
        let views = cx.global::<ViewRegistry>();
        for placement in [Placement::Left, Placement::Right, Placement::Main] {
            titles.extend(views.placed(placement).map(|view| view.title_key));
        }
        titles.extend(NoteMode::ALL.map(NoteMode::title_key));
        for key in titles {
            for lang in [Lang::PtBr, Lang::En] {
                assert_ne!(t_in(lang, key).as_ref(), key, "{lang:?}");
            }
        }
    });
}
