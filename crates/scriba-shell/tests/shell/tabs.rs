use super::*;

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
    type_text(cx, &scriba_shell::i18n::t("cmd.tab_close"));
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
    let dir = vault(&[("a.md", ""), ("b.md", ""), ("sub/c.md", "")]);
    let (shell, cx) = launch(cx, dir.path().join("b.md"));
    assert_eq!(tabs(&shell, cx), ["b.md"]);
    let mode = cx.update(|_, cx| shell.read(cx).vault().read(cx).mode);
    assert_eq!(mode, VaultMode::Standalone);
    let tree = cx.update(|_, cx| {
        let vault = shell.read(cx).vault().read(cx);
        vault
            .tree
            .iter()
            .map(|n| n.path.to_string())
            .collect::<Vec<_>>()
    });
    assert!(tree.iter().all(|path| !path.contains("sub")), "{tree:?}");
}

#[gpui_kit::test]
fn launching_with_a_missing_path_says_so(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (shell, cx) = launch(cx, dir.path().join("nada.md"));
    assert!(tabs(&shell, cx).is_empty());
    let shown = cx.update(|window, cx| window.notifications(cx).len());
    assert_eq!(shown, 1);
}
