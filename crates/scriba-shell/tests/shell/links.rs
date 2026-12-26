use super::*;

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

pub(super) fn missing(shell: &Shell, cx: &mut VisualTestContext, needle: &str) -> bool {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| {
        let at = editor.text().find(needle).unwrap();
        assert!(editor.bounds_for_offset(at).is_some(), "trecho desenhado");
        editor.link_is_missing_at(at)
    })
}

#[gpui_kit::test]
fn a_missing_link_is_drawn_muted_until_the_note_exists(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("inicio.md", "# Início\n\n[[Existente]] e [[Inexistente]]\n"),
        ("Existente.md", "# E\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");
    assert!(!missing(&shell, cx, "Existente"));
    assert!(missing(&shell, cx, "Inexistente"));

    click_text(&shell, cx, "Inexistente", Modifiers::default());
    keys(cx, "enter");
    open_note(&shell, cx, "inicio.md");
    assert!(!missing(&shell, cx, "Inexistente"));
}

#[gpui_kit::test]
fn external_and_attachment_links_are_not_missing(cx: &mut TestAppContext) {
    let dir = vault(&[(
        "inicio.md",
        "# Início\n\n[site](https://exemplo.com) [[foto.png]] [aqui](#topo) [pdf](doc.pdf)\n",
    )]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");
    for needle in ["site", "foto", "aqui", "pdf"] {
        assert!(!missing(&shell, cx, needle), "{needle}");
    }
}

#[gpui_kit::test]
fn a_missing_link_inside_an_embed_is_muted(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("inicio.md", "# Início\n\n![[a]]\n"),
        ("pasta/a.md", "[[./sub/achado]] e [[./sub/perdido]]\n"),
        ("pasta/sub/achado.md", "# A\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| {
        assert!(editor.embedded_link_is_missing("./sub/perdido"));
        assert!(!editor.embedded_link_is_missing("./sub/achado"));
    });
}

#[gpui_kit::test]
fn embedding_a_block_shows_the_whole_paragraph(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("inicio.md", "# Início\n\n![[Reuniao#^decisao]]\n"),
        (
            "Reuniao.md",
            "# Reunião\n\nprimeira linha\nsegunda [[sumiu]] ^decisao\n\noutro\n",
        ),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");
    refresh(&shell, cx);
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    // Uma folha embutida só é registrada quando tem link sem destino.
    let shown = editor.read_with(cx, |editor, _| editor.displayed_texts().join("\n"));
    assert!(shown.contains("primeira linha"), "{shown}");
    assert!(shown.contains("segunda sumiu"), "{shown}");
    assert!(!shown.contains("outro"), "{shown}");
}

fn save_note(shell: &Shell, cx: &mut VisualTestContext, path: &str, text: &str) {
    let path = vault_path(path);
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell
                .index()
                .update(cx, |index, cx| index.note_saved(&path, text, cx));
        });
    });
    settle(cx);
}

#[gpui_kit::test]
fn a_link_to_a_missing_block_id_is_missing_until_the_block_exists(cx: &mut TestAppContext) {
    let dir = vault(&[
        (
            "inicio.md",
            "# Início\n\n[[B#^nao]] e [[B#Título inexistente]]\n",
        ),
        ("B.md", "# B\n\ntexto\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");
    assert!(missing(&shell, cx, "B#^nao"));
    assert!(!missing(&shell, cx, "B#Título"));

    save_note(&shell, cx, "B.md", "# B\n\ntexto ^nao\n");
    assert!(!missing(&shell, cx, "B#^nao"));
}

#[gpui_kit::test]
fn clicking_a_missing_block_id_opens_the_note_at_the_top(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("inicio.md", "# Início\n\n[[B#^nao]]\n"),
        ("B.md", "# B\n\ntexto\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");
    click_text(&shell, cx, "B#^nao", Modifiers::default());
    assert!(!has_dialog(cx));
    assert_eq!(active(&shell, cx).as_deref(), Some("B.md"));
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    // O topo é logo depois do `# B`, que abre como título.
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.cursor()),
        "# B\n".len()
    );
}

#[gpui_kit::test]
fn arriving_by_a_fragment_flashes_the_block_or_section(cx: &mut TestAppContext) {
    let text = "# Reunião\n\nabertura\n\nficou decidido ^decisao\n\n## Decisões\n\num\n\n## Fim\n";
    let dir = vault(&[
        (
            "inicio.md",
            "# Início\n\n[[Reuniao#^decisao]] [[Reuniao#Decisões]]\n",
        ),
        ("Reuniao.md", text),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");
    click_text(&shell, cx, "Reuniao#^decisao", Modifiers::default());
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let start = text.find("ficou").unwrap();
    let block = start..text.find("\n\n## Decisões").unwrap();
    assert_eq!(editor.read_with(cx, |e, _| e.cursor()), start);
    assert_eq!(editor.read_with(cx, |e, _| e.flash_range()), Some(block));
    wait(cx, 2);
    assert_eq!(editor.read_with(cx, |e, _| e.flash_range()), None);

    open_note(&shell, cx, "inicio.md");
    click_text(&shell, cx, "Reuniao#Decisões", Modifiers::default());
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let from = text.find("## Decisões").unwrap();
    let range = editor.read_with(cx, |e, _| e.flash_range()).unwrap();
    assert_eq!(range.start, from);
    assert!(range.end > from);
}
