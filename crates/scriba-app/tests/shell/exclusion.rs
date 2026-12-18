use super::*;

fn exclude(shell: &Shell, cx: &mut VisualTestContext, folder: &str) {
    let store = cx.update(|_, cx| shell.read(cx).store().clone());
    cx.update(|_, cx| {
        store.update(cx, |store, cx| {
            store.update_config(|config| config.excluded_folders = vec![folder.into()], cx)
        })
    });
    settle(cx);
}

#[gpui_kit::test]
fn excluding_a_folder_hides_it_from_search_and_quick_open_without_reopening(
    cx: &mut TestAppContext,
) {
    let dir = vault(&[("Privado/segredo.md", "uma agulha\n"), ("a.md", "nada\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-shift-f");
    type_text(cx, "agulha");
    wait(cx, 1);
    assert!(
        cx.debug_bounds("hit-0").is_some(),
        "achada antes de excluir"
    );

    exclude(&shell, cx, "privado/");
    assert!(
        cx.debug_bounds("hit-0").is_none(),
        "a busca refeita some com ela"
    );

    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_quick_open(window, cx)
    });
    type_text(cx, "segredo");
    keys(cx, "enter");
    // Sem a nota na lista, o quick switcher oferece criar uma nova.
    assert_eq!(active(&shell, cx).as_deref(), Some("segredo.md"));
    assert!(dir.path().join("segredo.md").is_file());
}

#[gpui_kit::test]
fn links_into_an_excluded_folder_still_resolve(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("inicio.md", "# Início\n\nveja [[segredo]]\n"),
        ("Privado/segredo.md", "# Segredo\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    exclude(&shell, cx, "Privado");
    open_note(&shell, cx, "inicio.md");
    click_text(&shell, cx, "segredo", Modifiers::default());
    assert_eq!(active(&shell, cx).as_deref(), Some("Privado/segredo.md"));
    assert!(!dir.path().join("segredo.md").exists());
}

#[gpui_kit::test]
fn the_rail_search_button_puts_the_cursor_in_the_field(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "uma agulha\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let bounds = cx
        .debug_bounds("rail-search")
        .expect("botão da busca no trilho");
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
    type_text(cx, "agulha");
    wait(cx, 1);
    assert!(
        cx.debug_bounds("hit-0").is_some(),
        "a busca recebeu o texto"
    );
    assert_eq!(content(&dir, "a.md"), "uma agulha\n", "a nota não mudou");
}
