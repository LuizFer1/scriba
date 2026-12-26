use scriba_shell::settings::EditorAppearance;

use super::*;

const PATH: &str = "Projetos/Roteiro v0.7.md";

fn notes() -> TempDir {
    vault(&[
        (PATH, "texto\n"),
        ("Outra.md", "ver [[Roteiro v0.7]]\n"),
        ("Projetos/Irmã.md", "x"),
    ])
}

/// Foca o título e troca o nome por `name`.
fn type_title(cx: &mut VisualTestContext, name: &str) {
    let bounds = cx.debug_bounds("inline-title").expect("título");
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
    keys(cx, "ctrl-a");
    type_text(cx, name);
}

fn title_value(cx: &mut VisualTestContext, shell: &Shell) -> String {
    shell.read_with(cx, |shell, cx| shell.active_title(cx))
}

#[gpui_kit::test]
fn a_leading_heading_is_the_title_and_is_edited_in_place(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "---\nk: v\n---\n# Ata\n\ncorpo\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    assert!(cx.debug_bounds("inline-title").is_none());
    let before = cx.debug_bounds("leading-title").expect("o título");
    cx.simulate_click(before.center(), Modifiers::default());
    settle(cx);
    let after = cx.debug_bounds("leading-title").expect("o título no lugar");
    assert!((after.top() - before.top()).abs() < gpui_kit::px(1.));
    assert!((after.bottom() - before.bottom()).abs() < gpui_kit::px(1.));
    type_text(cx, "!");
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert_eq!(text.as_deref(), Some("---\nk: v\n---\n# Ata!\n\ncorpo\n"));
}

#[gpui_kit::test]
fn enter_renames_the_file_the_tab_and_the_links(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, PATH);
    open_note(&shell, cx, "Outra.md");
    open_note(&shell, cx, PATH);
    type_title(cx, "Roteiro v0.8");
    keys(cx, "enter");
    wait(cx, 5);
    assert_eq!(
        active(&shell, cx).as_deref(),
        Some("Projetos/Roteiro v0.8.md")
    );
    assert!(!dir.path().join(PATH).exists());
    assert_eq!(content(&dir, "Outra.md"), "ver [[Roteiro v0.8]]\n");
}

#[gpui_kit::test]
fn forbidden_characters_do_not_enter(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, PATH);
    type_title(cx, "a:b/c#d");
    assert_eq!(title_value(cx, &shell), "abcd");
}

#[gpui_kit::test]
fn escape_restores_the_name(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, PATH);
    type_title(cx, "Outro");
    keys(cx, "escape");
    assert_eq!(title_value(cx, &shell), "Roteiro v0.7");
    assert!(dir.path().join(PATH).exists());
}

#[gpui_kit::test]
fn an_existing_name_shows_the_error_and_the_title_returns(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, PATH);
    type_title(cx, "Irmã");
    keys(cx, "enter");
    assert_eq!(title_value(cx, &shell), "Roteiro v0.7");
    assert!(dir.path().join(PATH).exists());
    assert_eq!(content(&dir, "Projetos/Irmã.md"), "x");
    assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);
}

#[gpui_kit::test]
fn renaming_by_the_dialog_updates_the_title(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, PATH);
    rename(&shell, cx, PATH, "Novo", false);
    wait(cx, 5);
    assert_eq!(title_value(cx, &shell), "Novo");
}

#[gpui_kit::test]
fn the_title_can_be_turned_off(cx: &mut TestAppContext) {
    let dir = notes();
    let settings = Settings {
        editor: EditorAppearance {
            inline_title: false,
            ..EditorAppearance::default()
        },
        ..Settings::default()
    };
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, PATH);
    assert!(cx.debug_bounds("inline-title").is_none());
}

/// Texto sujo no salvamento manual e Enter no título: abre a pergunta.
fn ask_with_dirty_text(cx: &mut TestAppContext) -> (TempDir, Shell, &mut VisualTestContext) {
    let dir = notes();
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, PATH);
    click_text(&shell, cx, "texto", Modifiers::default());
    type_text(cx, "x");
    type_title(cx, "Outro nome");
    keys(cx, "enter");
    (dir, shell, cx)
}

#[gpui_kit::test]
fn manual_save_with_dirty_text_asks_then_saves_and_renames(cx: &mut TestAppContext) {
    let (dir, shell, cx) = ask_with_dirty_text(cx);
    assert!(has_dialog(cx));
    assert!(dir.path().join(PATH).exists());
    let save = cx.debug_bounds("save").expect("salvar");
    cx.simulate_click(save.center(), Modifiers::default());
    wait(cx, 5);
    assert!(dir.path().join("Projetos/Outro nome.md").exists());
    assert_eq!(title_value(cx, &shell), "Outro nome");
}

#[gpui_kit::test]
fn cancelling_the_question_puts_the_title_back(cx: &mut TestAppContext) {
    let (dir, shell, cx) = ask_with_dirty_text(cx);
    keys(cx, "escape");
    assert!(!has_dialog(cx));
    assert_eq!(title_value(cx, &shell), "Roteiro v0.7");
    assert!(dir.path().join(PATH).exists());
    // Sair do campo não pergunta de novo.
    click_text(&shell, cx, "texto", Modifiers::default());
    assert!(!has_dialog(cx));
}

#[gpui_kit::test]
fn the_unsaved_dialog_orders_cancel_discard_save(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = ask_with_dirty_text(cx);
    let x = |cx: &mut VisualTestContext, name: &'static str| {
        cx.debug_bounds(name).expect(name).origin.x
    };
    let (cancel, discard, save) = (x(cx, "cancel"), x(cx, "discard"), x(cx, "save"));
    assert!(cancel < discard && discard < save);
}
