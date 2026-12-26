use scriba_app::commands::Command;
use scriba_app::commands::shell::Handler;

use super::*;

#[gpui_kit::test]
fn every_command_view_and_mode_has_a_title_in_both_languages(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, pt_br_settings(), None);
        let mut titles: Vec<&str> = cx
            .global::<Commands>()
            .registry
            .iter()
            .map(|command| command.title_key)
            .collect();
        for placement in [Placement::Left, Placement::Right, Placement::Main] {
            titles.extend(views(cx, placement).iter().map(|view| view.title_key));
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
        scriba_app::init(cx, pt_br_settings(), None);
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
/// digita em qualquer campo. Escape só fecha o aviso de alarme, e só com ele aberto.
#[gpui_kit::test]
fn no_default_shortcut_is_a_bare_key(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, pt_br_settings(), None);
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
                    && *keys != "escape"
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
        // Do começo do texto: uma nota com `# Título` abre com o cursor depois dele.
        keys(cx, "ctrl-home ctrl-s");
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

#[gpui_kit::test]
fn ctrl_equals_zooms_in_and_survives_a_restart(cx: &mut TestAppContext) {
    use gpui_kit::component::ActiveTheme as _;
    let dir = vault(&[("a.md", "")]);
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-=");
    let saved = cx.update(|_, cx| app::settings(cx).clone());
    assert_eq!(saved.appearance.zoom, 1.1);
    keys(cx, "ctrl--");
    keys(cx, "ctrl-=");
    keys(cx, "ctrl-0");
    assert_eq!(cx.update(|_, cx| app::settings(cx).appearance.zoom), 1.0);
    cx.update(|_, cx| {
        scriba_app::init(cx, saved, None);
        let rem = cx.theme().font_size;
        assert_eq!(rem, gpui_kit::px(scriba_app::theme::UI_FONT_SIZE * 1.1));
    });
}

#[gpui_kit::test]
fn the_fold_commands_hide_and_restore_without_touching_the_file(cx: &mut TestAppContext) {
    const NOTE: &str = "# A\n\num\n\n# B\n\ndois\n\n# C\n\ntres\n";
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let hidden = |cx: &mut VisualTestContext| editor.read_with(cx, |e, _| e.hidden_count());
    let before = hidden(cx);

    run_from_palette(cx, "cmd.fold_all");
    assert!(hidden(cx) > before);
    run_from_palette(cx, "cmd.unfold_all");
    assert_eq!(hidden(cx), before);
    keys(cx, "ctrl-shift-[");
    assert!(hidden(cx) > before);
    keys(cx, "ctrl-shift-]");
    assert_eq!(hidden(cx), before);

    // Cursor no corpo de B: o alternar dobra B.
    let body = NOTE.find("dois").unwrap();
    editor.update(cx, |e, cx| e.select(body..body, cx));
    run_from_palette(cx, "cmd.fold_toggle");
    assert!(hidden(cx) > before);
    run_from_palette(cx, "cmd.fold_toggle");
    assert_eq!(hidden(cx), before);

    editor.update(cx, |e, cx| e.select(0..0, cx));
    run_from_palette(cx, "cmd.fold_toggle");
    assert!(hidden(cx) > before);
    run_from_palette(cx, "cmd.fold_toggle");
    assert_eq!(hidden(cx), before);

    keys(cx, "ctrl-s");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), NOTE);
}

#[gpui_kit::test]
fn properties_add_writes_the_block_to_disk_after_the_autosave_delay(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "corpo\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");

    keys(cx, "ctrl-;");
    assert_eq!(content(&dir, "a.md"), "corpo\n");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "---\nproperty: \"\"\n---\ncorpo\n");

    keys(cx, "ctrl-z");
    wait(cx, 2);
    assert_eq!(content(&dir, "a.md"), "corpo\n");
}

#[gpui_kit::test]
fn alt_up_moves_the_list_item_with_its_children_and_ctrl_z_undoes(cx: &mut TestAppContext) {
    const NOTE: &str = "- a\n- b\n  - c\n";
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let text = |cx: &mut VisualTestContext| editor.read_with(cx, |e, _| e.text().to_owned());
    let at = NOTE.find('b').unwrap();
    editor.update(cx, |e, cx| e.select(at..at, cx));

    keys(cx, "alt-up");
    assert_eq!(text(cx), "- b\n  - c\n- a\n");
    keys(cx, "ctrl-z");
    assert_eq!(text(cx), NOTE);
}

#[gpui_kit::test]
fn copy_code_block_puts_the_code_without_fences_on_the_clipboard(cx: &mut TestAppContext) {
    const NOTE: &str = "texto\n\n```rust\nfn a() {}\nlet b;\n```\n";
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let at = NOTE.find("let").unwrap();
    editor.update(cx, |e, cx| e.select(at..at, cx));

    run_from_palette(cx, "cmd.copy_code_block");
    let clipboard = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(clipboard.as_deref(), Some("fn a() {}\nlet b;\n"));
}

#[gpui_kit::test]
fn alt_up_in_a_palette_field_leaves_the_note_alone(cx: &mut TestAppContext) {
    const NOTE: &str = "- a\n- b\n";
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let at = NOTE.find('b').unwrap();
    editor.update(cx, |e, cx| e.select(at..at, cx));

    keys(cx, "ctrl-p");
    keys(cx, "alt-up");
    assert_eq!(editor.read_with(cx, |e, _| e.text().to_owned()), NOTE);
}

#[gpui_kit::test]
fn every_shortcut_area_has_a_heading_in_both_languages(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, pt_br_settings(), None);
        for command in cx.global::<Commands>().registry.iter() {
            let area = command.id.split('.').next().unwrap();
            let key = format!("settings.keyboard.area.{area}");
            for lang in [Lang::PtBr, Lang::En] {
                assert_ne!(t_in(lang, &key).as_ref(), key, "{key}");
            }
        }
    });
}

/// A paleta e a página de atalhos listam os comandos na ordem de registro.
#[gpui_kit::test]
fn commands_keep_their_order(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, pt_br_settings(), None);
    });
    cx.update(|cx| {
        let ids: Vec<&str> = cx
            .global::<Commands>()
            .registry
            .iter()
            .map(|command| command.id)
            .collect();
        assert_eq!(ids, ORDER);
    });
}

/// O que a base não sabe pelo nome do comando, o registro diz.
#[gpui_kit::test]
fn commands_say_where_they_show(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, pt_br_settings(), None);
    });
    cx.update(|cx| {
        let registry = &cx.global::<Commands>().registry;
        let ids = |asks: fn(&Command<Handler>) -> bool| -> Vec<&str> {
            let asking = registry.iter().filter(|command| asks(command));
            asking.map(|command| command.id).collect()
        };
        assert_eq!(
            ids(|command| !command.standalone),
            ["view.toggle_right_sidebar", "note.daily"]
        );
        assert_eq!(
            ids(|command| command.on_empty_pane.is_some()),
            ["note.daily"]
        );
        assert_eq!(
            ids(|command| command.in_note_menu),
            ["note.export_html", "note.export_pdf"]
        );
        assert_eq!(
            ids(|command| command.group == Some("editor")),
            ["view.search", "note.daily"]
        );
    });
}

pub(super) const ORDER: [&str; 105] = [
    "note.new",
    "base.new",
    "folder.new",
    "vault.open",
    "vault.close",
    "vault.back",
    "workspace.save",
    "workspace.load",
    "workspace.delete",
    "note.quick_open",
    "tab.close",
    "nav.back",
    "nav.forward",
    "tab.next",
    "tab.previous",
    "tab.pin",
    "tab.close_others",
    "tab.close_right",
    "tab.split",
    "file.save",
    "view.toggle_sidebar",
    "view.toggle_right_sidebar",
    "view.theme_toggle",
    "settings.open_folder",
    "theme.create_example",
    "view.theme_light",
    "view.theme_dark",
    "view.theme_system",
    "view.zoom_in",
    "view.zoom_out",
    "view.zoom_reset",
    "editor.mode_cycle",
    "editor.mode_live",
    "editor.mode_source",
    "editor.mode_reading",
    "base.toggle_source",
    "base.focus_table",
    "query.focus_results",
    "palette.open",
    "settings.open",
    "note.rename",
    "note.delete",
    "note.reveal",
    "note.move",
    "note.copy_path",
    "note.export_html",
    "note.export_pdf",
    "note.extract",
    "note.merge",
    "view.search",
    "view.tags",
    "view.backlinks",
    "view.outgoing",
    "view.outline",
    "note.daily",
    "template.insert",
    "note.favorite",
    "update.check",
    "update.restart",
    "app.quit",
    "format.bold",
    "format.italic",
    "format.strikethrough",
    "format.highlight",
    "format.comment",
    "format.code",
    "format.link",
    "format.heading1",
    "format.heading2",
    "format.heading3",
    "format.heading4",
    "format.heading5",
    "format.heading6",
    "editor.paste_plain",
    "editor.move_item_up",
    "editor.move_item_down",
    "editor.copy_code_block",
    "editor.find",
    "editor.replace",
    "editor.fold_all",
    "editor.unfold_all",
    "properties.add",
    "editor.fold_toggle",
    "format.heading_none",
    "format.bullet_list",
    "format.numbered_list",
    "format.task_list",
    "format.quote",
    "format.code_block",
    "tasks.open",
    "time.toggle",
    "calendar.open",
    "graph.open",
    "calendar.new",
    "report.open",
    "report.session_add",
    "report.session_close",
    "pomodoro.open",
    "pomodoro.toggle",
    "alarm.new",
    "alarm.snooze5",
    "alarm.snooze10",
    "alarm.snooze15",
    "alarm.dismiss",
    "alarm.close_notice",
];
