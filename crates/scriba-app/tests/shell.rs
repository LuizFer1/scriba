//! A janela principal numa tela de mentira, sobre um vault temporário.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};
use scriba_app::app::{self, Launch};
use scriba_app::commands::shell::{Commands, rebind};
use scriba_app::editor::EditorMode;
use scriba_app::i18n::{Lang, t_in};
use scriba_app::settings::{PaneSession, Settings, VaultSession};
use scriba_app::views::{CALENDAR_VIEW, Services, host};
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
    keys(cx, "ctrl-shift-enter");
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

/// No ABNT2 e em outros layouts, Ctrl+Alt é o AltGr: um atalho assim tira
/// caracteres de quem digita.
#[gpui_kit::test]
fn no_default_shortcut_uses_ctrl_and_alt(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(cx, Settings::default(), None);
    });
    cx.add_window_view(|_, cx| scriba_app::editor::MarkdownEditor::new("", cx));
    cx.update(|cx| {
        let mut offending: Vec<String> = cx
            .global::<Commands>()
            .registry
            .iter()
            .flat_map(|command| command.default_keys.iter().map(move |k| (command.id, *k)))
            .filter(|(_, keys)| {
                scriba_app::commands::strokes(keys)
                    .unwrap()
                    .iter()
                    .any(|stroke| stroke.modifiers.control && stroke.modifiers.alt)
            })
            .map(|(id, keys)| format!("{id}: {keys}"))
            .collect();
        // Os do editor e dos componentes que escrevem um caractere.
        let keymap = cx.key_bindings();
        for binding in keymap.borrow().bindings() {
            for stroke in binding.keystrokes() {
                let modifiers = stroke.inner().modifiers;
                if modifiers.control && modifiers.alt && stroke.inner().key.chars().count() == 1 {
                    let key = &stroke.inner().key;
                    offending.push(format!("{}: ctrl-alt-{key}", binding.action().name()));
                }
            }
        }
        assert_eq!(offending, Vec::<String>::new());
    });
}

/// Os atalhos do app valem em toda a janela: uma tecla sozinha tomaria o que se
/// digita em qualquer campo.
#[gpui_kit::test]
fn no_default_shortcut_is_a_bare_key(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(cx, Settings::default(), None);
    });
    cx.update(|cx| {
        let bare: Vec<String> = cx
            .global::<Commands>()
            .registry
            .iter()
            .flat_map(|command| command.default_keys.iter().map(move |k| (command.id, *k)))
            .filter(|(_, keys)| {
                let strokes = scriba_app::commands::strokes(keys).unwrap();
                let first = &strokes[0];
                let function = first.key.len() > 1
                    && first.key.starts_with('f')
                    && first.key[1..].bytes().all(|b| b.is_ascii_digit());
                let modifiers = first.modifiers;
                !(modifiers.control || modifiers.alt || modifiers.platform || function)
            })
            .map(|(id, keys)| format!("{id}: {keys}"))
            .collect();
        assert_eq!(bare, Vec::<String>::new());
    });
}

#[gpui_kit::test]
fn the_shell_fields_take_plain_keys_and_arrows(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("a.md", ""),
        (
            "b.md",
            "uma agulha aqui
",
        ),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());

    // Troca rápida de nota.
    keys(cx, "ctrl-o");
    type_text(cx, "tde now ");
    keys(cx, "left");
    type_text(cx, "m");
    keys(cx, "enter");
    assert_eq!(active(&shell, cx).as_deref(), Some("tde nowm.md"));

    // Renomear.
    keys(cx, "f2");
    keys(cx, "ctrl-a");
    type_text(cx, "lutn 0+=-");
    keys(cx, "left");
    type_text(cx, "s");
    keys(cx, "enter");
    assert_eq!(active(&shell, cx).as_deref(), Some("lutn 0+=s-.md"));

    // Painel de busca.
    keys(cx, "ctrl-shift-f");
    type_text(cx, "agua");
    keys(cx, "left");
    type_text(cx, "lh");
    wait(cx, 1);
    keys(cx, "enter");
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
}

#[gpui_kit::test]
fn opening_and_saving_without_edits_keeps_every_byte(cx: &mut TestAppContext) {
    const SAMPLES: [(&str, &str); 6] = [
        ("lf.md", "# Título\n\n- [ ] ação\n"),
        ("lf-sem-fim.md", "# Título\n\ntexto"),
        ("crlf.md", "# Título\r\n\r\ntexto\r\n"),
        ("crlf-sem-fim.md", "um\r\ndois"),
        ("bom.md", "\u{feff}# Com BOM\r\nlinha\r\n"),
        ("misto.md", "um\r\ndois\ntrês\r\n"),
    ];
    let dir = vault(&SAMPLES);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    for (path, original) in SAMPLES {
        open_note(&shell, cx, path);
        keys(cx, "ctrl-s");
        wait(cx, 2);
        assert_eq!(content(&dir, path), original, "{path}: só abrir e salvar");

        // Digitar e apagar volta ao mesmo texto: nada é regravado.
        type_text(cx, "x");
        keys(cx, "backspace ctrl-s");
        wait(cx, 2);
        assert_eq!(content(&dir, path), original, "{path}: digitar e apagar");

        // Uma letra a mais: só ela muda, com BOM, quebras e fim preservados.
        type_text(cx, "x");
        wait(cx, 2);
        let expected = match original.strip_prefix('\u{feff}') {
            Some(rest) => format!("\u{feff}x{rest}"),
            None => format!("x{original}"),
        };
        assert_eq!(content(&dir, path), expected, "{path}: uma letra");
        keys(cx, "ctrl-w");
    }
}

#[gpui_kit::test]
fn the_editor_follows_modes_and_settings(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "# Um\n\ntexto\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.mode()),
        EditorMode::LivePreview
    );
    keys(cx, "ctrl-shift-e");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.mode()),
        EditorMode::Source
    );
    keys(cx, "ctrl-shift-e");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.mode()),
        EditorMode::Reading
    );
    // Em leitura o teclado não muda a nota.
    type_text(cx, "zzz");
    assert_eq!(editor.read_with(cx, |editor, _| editor.text().len()), 12);

    cx.update(|_, cx| {
        app::update_settings(cx, |settings| {
            settings.editor.font_size = 21.;
            settings.editor.line_height = 2.0;
            settings.editor.max_line_width = 900.;
            settings.editor.text_font = Some("Georgia".into());
        });
    });
    settle(cx);
    let appearance = editor.read_with(cx, |editor, _| editor.appearance().clone());
    assert_eq!(appearance.font_size, gpui_kit::px(21.));
    assert_eq!(appearance.line_height, 2.0);
    assert_eq!(appearance.max_line_width, Some(gpui_kit::px(900.)));
    assert_eq!(appearance.font_family.as_deref(), Some("Georgia"));
}

/// Clica no texto que começa em `needle` na nota em foco.
fn click_text(shell: &Shell, cx: &mut VisualTestContext, needle: &str, modifiers: Modifiers) {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let bounds = editor.read_with(cx, |editor, _| {
        let at = editor.text().find(needle).unwrap();
        editor.bounds_for_offset(at).unwrap()
    });
    let position = gpui_kit::point(bounds.origin.x + gpui_kit::px(4.), bounds.center().y);
    cx.simulate_click(position, modifiers);
    settle(cx);
}

#[gpui_kit::test]
fn clicking_a_link_navigates_and_ctrl_click_opens_a_tab(cx: &mut TestAppContext) {
    let dir = vault(&[
        (
            "inicio.md",
            "# Início\n\nveja [[destino]]\n\n[outra](p/outra.md)\n",
        ),
        ("destino.md", "# Destino\n"),
        ("p/outra.md", "# Outra\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");

    click_text(&shell, cx, "destino", Modifiers::default());
    assert_eq!(tabs(&shell, cx), ["destino.md"]);

    open_note(&shell, cx, "inicio.md");
    let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));
    click_text(&shell, cx, "outra", secondary);
    assert_eq!(tabs(&shell, cx), ["destino.md", "inicio.md", "p/outra.md"]);
    assert_eq!(active(&shell, cx).as_deref(), Some("p/outra.md"));
}

#[gpui_kit::test]
fn a_link_to_a_missing_note_offers_to_create_it(cx: &mut TestAppContext) {
    let dir = vault(&[("inicio.md", "# Início\n\n[[pasta/Nova nota]]\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");
    click_text(&shell, cx, "pasta", Modifiers::default());
    assert!(has_dialog(cx));
    assert!(!dir.path().join("pasta/Nova nota.md").exists());
    keys(cx, "enter");
    assert!(dir.path().join("pasta/Nova nota.md").is_file());
    assert_eq!(active(&shell, cx).as_deref(), Some("pasta/Nova nota.md"));
}

fn rename(shell: &Shell, cx: &mut VisualTestContext, path: &str, name: &str, is_dir: bool) {
    let path = scriba_core::vault::VaultPath::new(path).unwrap();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.prompt_rename(path, is_dir, window, cx)
        });
    });
    settle(cx);
    // O nome sugerido vem selecionado.
    type_text(cx, name);
    keys(cx, "enter");
}

#[gpui_kit::test]
fn renaming_updates_the_links_in_open_and_closed_notes(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("aberta.md", "ver [[velho]] e [[velho#Parte|aqui]]\n"),
        (
            "fechada.md",
            "\u{feff}# F\r\n\r\n![[velho]] [t](velho.md)\r\n",
        ),
        ("velho.md", "# Velho\n\n[[aberta]]\n"),
        ("alheia.md", "[[outra coisa]]\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "aberta.md");
    rename(&shell, cx, "velho.md", "novo", false);

    assert_eq!(
        content(&dir, "aberta.md"),
        "ver [[novo]] e [[novo#Parte|aqui]]\n"
    );
    assert_eq!(
        content(&dir, "fechada.md"),
        "\u{feff}# F\r\n\r\n![[novo]] [t](novo.md)\r\n"
    );
    assert_eq!(content(&dir, "alheia.md"), "[[outra coisa]]\n");
    assert!(dir.path().join("novo.md").is_file());
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), "ver [[novo]] e [[novo#Parte|aqui]]\n");
    });
    // O índice acompanha: os três links de volta continuam sendo backlinks.
    let backlinks = shell.read_with(cx, |shell, cx| {
        let path = scriba_core::vault::VaultPath::new("novo.md").unwrap();
        shell.index().read(cx).data().links.backlinks(&path).len()
    });
    assert_eq!(backlinks, 4);
}

#[gpui_kit::test]
fn renaming_a_folder_updates_links_written_with_the_path(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("a.md", "[[projetos/plano]] [x](projetos/plano.md)\n"),
        ("projetos/plano.md", "[volta](../a.md)\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "projetos/plano.md");
    rename(&shell, cx, "projetos", "trabalho", true);
    assert_eq!(
        content(&dir, "a.md"),
        "[[trabalho/plano]] [x](trabalho/plano.md)\n"
    );
    assert_eq!(tabs(&shell, cx), ["trabalho/plano.md"]);
}

#[gpui_kit::test]
fn with_manual_save_a_rename_asks_before_rewriting(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "[[b]]\n"), ("b.md", "")]);
    let settings = Settings {
        autosave: false,
        ..Settings::default()
    };
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "x");
    rename(&shell, cx, "b.md", "c", false);
    // Nada muda antes da resposta.
    assert!(has_dialog(cx));
    assert!(dir.path().join("b.md").is_file());
    assert_eq!(content(&dir, "a.md"), "[[b]]\n");
}

#[gpui_kit::test]
fn moving_a_note_to_a_folder_updates_its_links_and_the_links_to_it(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("nota.md", "[x](./outra.md) [nome](outra.md)\n"),
        ("outra.md", "[volta](./nota.md) [nome](nota.md)\n"),
        ("pasta/ja.md", ""),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "nota.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.move_into(
            &vault_path("nota.md"),
            Some(&vault_path("pasta")),
            window,
            cx,
        )
    });
    assert_eq!(tabs(&shell, cx), ["pasta/nota.md"]);
    // Os caminhos relativos são reescritos. O que o núcleo ainda resolve pelo
    // nome do arquivo (`outra.md`, `nota.md`) fica como estava.
    assert_eq!(
        content(&dir, "pasta/nota.md"),
        "[x](../outra.md) [nome](outra.md)\n"
    );
    assert_eq!(
        content(&dir, "outra.md"),
        "[volta](./pasta/nota.md) [nome](nota.md)\n"
    );
}

fn vault_path(path: &str) -> scriba_core::vault::VaultPath {
    scriba_core::vault::VaultPath::new(path).unwrap()
}

fn on_shell(
    shell: &Shell,
    cx: &mut VisualTestContext,
    run: impl FnOnce(&mut Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<Workspace>),
) {
    cx.update(|window, cx| shell.update(cx, |shell, cx| run(shell, window, cx)));
    settle(cx);
}

#[gpui_kit::test]
fn a_session_kept_in_the_settings_moves_into_the_vault(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let mut settings = Settings::default();
    settings.sessions.insert(
        dir.path().display().to_string(),
        VaultSession {
            panes: vec![PaneSession {
                tabs: vec!["a.md".into()],
                active: 0,
            }],
            ..VaultSession::default()
        },
    );
    let (shell, cx) = open(cx, settings, dir.path());
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    assert!(content(&dir, ".scriba/session.json").contains("a.md"));
    cx.update(|_, cx| assert!(app::settings(cx).sessions.is_empty()));
}

#[gpui_kit::test]
fn favorites_are_kept_in_the_vault_and_follow_renames(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    on_shell(&shell, cx, |shell, _, cx| shell.toggle_active_favorite(cx));
    assert!(content(&dir, ".scriba/favorites.json").contains("a.md"));
    assert!(
        cx.debug_bounds("favorite-a.md").is_some(),
        "na barra lateral"
    );

    rename(&shell, cx, "a.md", "z", false);
    assert!(content(&dir, ".scriba/favorites.json").contains("z.md"));
    assert!(cx.debug_bounds("favorite-z.md").is_some());

    on_shell(&shell, cx, |shell, _, cx| {
        shell.toggle_favorite(&vault_path("z.md"), cx)
    });
    assert!(cx.debug_bounds("favorite-z.md").is_none());
    assert!(!content(&dir, ".scriba/favorites.json").contains("z.md"));
}

#[gpui_kit::test]
fn the_daily_note_comes_from_its_template(cx: &mut TestAppContext) {
    // Um formato sem datas deixa o nome fixo.
    let dir = vault(&[
        (
            ".scriba/config.json",
            r#"{"daily_folder":"Diario","daily_format":"Hoje","daily_template":"Templates/dia.md"}"#,
        ),
        ("Templates/dia.md", "# {{title}}\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-shift-d");
    assert_eq!(active(&shell, cx).as_deref(), Some("Diario/Hoje.md"));
    assert_eq!(content(&dir, "Diario/Hoje.md"), "# Hoje\n");

    // De novo só abre: nada é reescrito.
    type_text(cx, "x");
    wait(cx, 2);
    let written = content(&dir, "Diario/Hoje.md");
    keys(cx, "ctrl-shift-d");
    assert_eq!(content(&dir, "Diario/Hoje.md"), written);
    assert_eq!(tabs(&shell, cx), ["Diario/Hoje.md"]);
}

#[gpui_kit::test]
fn a_template_is_inserted_with_the_line_endings_of_the_note(cx: &mut TestAppContext) {
    let dir = vault(&[("Templates/m.md", "de {{title}}\n"), ("nota.md", "fim\r\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "nota.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.insert_template(&vault_path("Templates/m.md"), window, cx)
    });
    wait(cx, 2);
    assert_eq!(content(&dir, "nota.md"), "de nota\r\nfim\r\n");
}

#[gpui_kit::test]
fn the_quick_switcher_creates_a_note_that_does_not_exist(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_quick_open(window, cx)
    });
    type_text(cx, "Ideia");
    keys(cx, "enter");
    assert!(dir.path().join("Ideia.md").is_file());
    assert_eq!(active(&shell, cx).as_deref(), Some("Ideia.md"));
}

#[gpui_kit::test]
fn the_search_view_opens_the_first_result(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "nada\n"), ("b.md", "um\n\numa agulha aqui\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-shift-f");
    type_text(cx, "agulha");
    wait(cx, 1);
    keys(cx, "enter");
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| {
        assert_eq!(&editor.text()[editor.selection()], "agulha");
    });
}

#[gpui_kit::test]
fn the_note_panels_render_with_content(cx: &mut TestAppContext) {
    let dir = vault(&[
        (
            "a.md",
            "---\ntags: [x/y]\n---\n# Um\n## Dois\n\n[[b]] [[falta]]\n",
        ),
        ("b.md", "[[a]] #x\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    for view in ["backlinks", "outline", "tags", "search"] {
        on_shell(&shell, cx, |shell, window, cx| {
            shell.open_view(view, window, cx)
        });
    }
}

#[gpui_kit::test]
fn changed_shortcuts_apply_without_restarting(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    cx.update(|_, cx| {
        app::update_settings(cx, |s| {
            s.keybindings.insert("tab.close".into(), "ctrl-k".into());
        });
        rebind(cx);
    });
    keys(cx, "ctrl-w");
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    keys(cx, "ctrl-k");
    assert!(tabs(&shell, cx).is_empty());

    cx.update(|_, cx| {
        app::update_settings(cx, |s| s.keybindings.clear());
        rebind(cx);
    });
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-k");
    assert_eq!(tabs(&shell, cx), ["a.md"]);
    keys(cx, "ctrl-w");
    assert!(tabs(&shell, cx).is_empty());
}

#[gpui_kit::test]
#[ignore = "manda arquivos para a lixeira do sistema"]
fn deleting_open_notes_and_folders_closes_their_tabs(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("scriba-teste-nota.md", ""),
        ("scriba-teste-pasta/x.md", ""),
        ("scriba-teste-pasta/y.md", ""),
        ("fica.md", ""),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    for note in [
        "fica.md",
        "scriba-teste-pasta/x.md",
        "scriba-teste-pasta/y.md",
        "scriba-teste-nota.md",
    ] {
        open_note(&shell, cx, note);
    }
    on_shell(&shell, cx, |shell, _, cx| {
        shell.toggle_favorite(&vault_path("scriba-teste-pasta/x.md"), cx)
    });
    // Apagar a nota logo depois de digitar: o salvamento pendente não a recria.
    type_text(cx, "texto");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.confirm_delete(vault_path("scriba-teste-nota.md"), false, window, cx)
    });
    keys(cx, "enter");
    wait(cx, 2);
    assert!(!dir.path().join("scriba-teste-nota.md").exists());
    assert_eq!(tabs(&shell, cx).len(), 3);

    on_shell(&shell, cx, |shell, window, cx| {
        shell.confirm_delete(vault_path("scriba-teste-pasta"), true, window, cx)
    });
    keys(cx, "enter");
    wait(cx, 2);
    assert!(!dir.path().join("scriba-teste-pasta").exists());
    assert_eq!(tabs(&shell, cx), ["fica.md"]);
    assert!(!content(&dir, ".scriba/favorites.json").contains("x.md"));
    let known = shell.read_with(cx, |shell, cx| {
        shell.index().read(cx).data().files().count()
    });
    assert_eq!(known, 1);
}

#[gpui_kit::test]
fn formatting_commands_reach_the_active_editor(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "palavra\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.select(0..7, cx)));
    keys(cx, "ctrl-i");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "*palavra*\n");
}

#[gpui_kit::test]
fn shortcuts_survive_the_focused_view_going_away(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-shift-f");
    // O campo de busca, que tinha o foco, sai da tela.
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("tags", window, cx)
    });
    keys(cx, "ctrl-w");
    assert!(tabs(&shell, cx).is_empty());
}

fn find_open(shell: &Shell, cx: &mut VisualTestContext) -> bool {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| editor.find_status().is_some())
}

#[gpui_kit::test]
fn editor_shortcuts_apply_only_inside_the_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "palavra\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.select(0..7, cx)));
    keys(cx, "ctrl-b");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "**palavra**\n");

    // Ctrl+F abre a busca da nota e Esc a fecha.
    assert!(!find_open(&shell, cx));
    keys(cx, "ctrl-f");
    assert!(find_open(&shell, cx));
    keys(cx, "escape");
    assert!(!find_open(&shell, cx));
    keys(cx, "ctrl-h");
    assert!(find_open(&shell, cx));
    keys(cx, "escape");
    assert!(!find_open(&shell, cx));
}

#[gpui_kit::test]
fn the_find_shortcut_can_be_moved_like_any_other(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "palavra\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    cx.update(|_, cx| {
        app::update_settings(cx, |s| {
            s.keybindings
                .insert("editor.find".into(), "ctrl-alt-f".into());
        });
        rebind(cx);
    });
    keys(cx, "ctrl-f");
    assert!(
        !find_open(&shell, cx),
        "o atalho antigo do editor sai junto"
    );
    keys(cx, "ctrl-alt-f");
    assert!(find_open(&shell, cx));
}

#[gpui_kit::test]
fn views_read_and_change_notes_through_the_window(cx: &mut TestAppContext) {
    let dir = vault(&[("aberta.md", "- [ ] a\r\n"), ("fechada.md", "- [ ] f\r\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "aberta.md");
    type_text(cx, "x");
    let read = |cx: &mut VisualTestContext, path: &str| {
        shell.read_with(cx, |shell, cx| {
            shell.read_note(&vault_path(path), cx).unwrap()
        })
    };
    assert_eq!(read(cx, "aberta.md"), "x- [ ] a\r\n", "o que está na aba");

    for path in ["aberta.md", "fechada.md"] {
        on_shell(&shell, cx, |shell, window, cx| {
            shell
                .edit_note(
                    &vault_path(path),
                    |text| text.replace("[ ]", "[x]"),
                    window,
                    cx,
                )
                .unwrap();
        });
    }
    assert_eq!(content(&dir, "aberta.md"), "x- [x] a\r\n");
    assert_eq!(content(&dir, "fechada.md"), "- [x] f\r\n");
    assert_eq!(read(cx, "aberta.md"), "x- [x] a\r\n");
    assert_eq!(tabs(&shell, cx), ["aberta.md"], "nada é aberto");
}

/// O topo do texto `needle` na nota ativa.
fn top_of(shell: &Shell, cx: &mut VisualTestContext, needle: &str) -> f32 {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let bounds = editor.read_with(cx, |editor, _| {
        editor.bounds_for_offset(editor.text().find(needle).unwrap())
    });
    f32::from(bounds.expect("trecho desenhado").origin.y)
}

#[gpui_kit::test]
fn images_and_embeds_created_later_appear(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "texto\n\n![[outra]]\n\n![[alta.svg]]\n\nfim\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    assert!(
        cx.debug_bounds("embed-1").is_none(),
        "a nota ainda não existe"
    );
    let before = top_of(&shell, cx, "fim");

    std::fs::write(dir.path().join("outra.md"), "# Chegou\n").unwrap();
    refresh(&shell, cx);
    assert!(cx.debug_bounds("embed-1").is_some(), "o embed apareceu");
    let with_embed = top_of(&shell, cx, "fim");

    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="300"><rect width="40" height="300" fill="#808080"/></svg>"##;
    std::fs::write(dir.path().join("alta.svg"), svg).unwrap();
    refresh(&shell, cx);
    // A imagem é lida em segundo plano.
    settle(cx);
    let with_image = top_of(&shell, cx, "fim");
    assert!(
        with_image - with_embed >= 200.,
        "a imagem apareceu: {before} {with_embed} {with_image}"
    );

    // Uma imagem alterada é lida de novo, não a que já estava decodificada.
    std::fs::write(dir.path().join("alta.svg"), svg.replace("300", "600")).unwrap();
    refresh(&shell, cx);
    settle(cx);
    let after_change = top_of(&shell, cx, "fim");
    assert!(
        after_change - with_image >= 200.,
        "a imagem alterada apareceu: {with_image} {after_change}"
    );
}

#[gpui_kit::test]
fn external_links_go_to_the_system_and_other_schemes_do_not(cx: &mut TestAppContext) {
    let dir = vault(&[(
        "a.md",
        "texto\n\n[arquivo](file:///etc/passwd)\n\n[site](https://example.com/pagina)\n",
    )]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");

    click_text(&shell, cx, "arquivo", Modifiers::none());
    assert_eq!(cx.opened_url(), None);
    click_text(&shell, cx, "site", Modifiers::none());
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/pagina")
    );
    assert_eq!(tabs(&shell, cx), ["a.md"]);
}

#[gpui_kit::test]
fn the_status_bar_says_while_the_vault_is_being_indexed(cx: &mut TestAppContext) {
    let first = vault(&[("a.md", "x\n")]);
    let second = vault(&[("b.md", "y\n")]);
    let (shell, cx) = open(cx, Settings::default(), first.path());
    assert!(cx.debug_bounds("status-indexing").is_none());

    let path = second.path().to_path_buf();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&path, window, cx));
    });
    // Desenha antes de o trabalho em segundo plano correr.
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("status-indexing").is_some());
    settle(cx);
    assert!(cx.debug_bounds("status-indexing").is_none());
}

#[gpui_kit::test]
fn reopening_a_view_tab_gives_it_the_focus_back(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let open_calendar = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_view(CALENDAR_VIEW, window, cx));
        });
        settle(cx);
        cx.update(|window, cx| window.focused(cx))
            .expect("algo em foco")
    };
    let view = open_calendar(cx);

    open_note(&shell, cx, "a.md");
    assert_ne!(
        cx.update(|window, cx| window.focused(cx)),
        Some(view.clone())
    );
    // A aba já existe: a vista não é construída de novo.
    assert_eq!(open_calendar(cx), view);
}

#[gpui_kit::test]
fn the_status_bar_leaves_when_it_has_nothing_to_show(cx: &mut TestAppContext) {
    let dir = vault(&[(
        "a.md", "um
",
    )]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    assert!(cx.debug_bounds("status-bar").is_some(), "com nota");

    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_view(CALENDAR_VIEW, window, cx));
    });
    settle(cx);
    assert!(
        cx.debug_bounds("status-bar").is_none(),
        "vista, sem indicadores"
    );

    // Um indicador a traz de volta.
    cx.update(|_, cx| {
        let timers = cx.global::<Services>().timers.clone();
        timers.update(cx, |timers, cx| timers.toggle_stopwatch(cx));
    });
    settle(cx);
    assert!(cx.debug_bounds("status-bar").is_some(), "com indicador");
}

#[gpui_kit::test]
fn the_plain_stopwatch_shows_in_the_status_bar(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\n")]);
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    let at = |cx: &mut VisualTestContext, time: &'static str| {
        cx.update(|_, cx| {
            host::set_clock(cx, move || time.parse().expect("uma data"));
        });
    };
    let toggle = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let timers = cx.global::<Services>().timers.clone();
            timers.update(cx, |timers, cx| timers.toggle_stopwatch(cx));
        });
        settle(cx);
    };
    assert!(cx.debug_bounds("status-stopwatch").is_none());

    at(cx, "2026-03-02T10:00:00-03:00[America/Sao_Paulo]");
    toggle(cx);
    assert!(cx.debug_bounds("status-stopwatch").is_some(), "correndo");
    at(cx, "2026-03-02T10:01:30-03:00[America/Sao_Paulo]");
    toggle(cx);
    assert!(cx.debug_bounds("status-stopwatch").is_some(), "pausado");

    cx.update(|_, cx| {
        let timers = cx.global::<Services>().timers.clone();
        timers.update(cx, |timers, cx| timers.reset_stopwatch(cx));
    });
    settle(cx);
    assert!(cx.debug_bounds("status-stopwatch").is_none(), "zerado");
}
