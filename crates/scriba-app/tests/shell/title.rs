use scriba_app::settings::EditorAppearance;

use super::*;

const PATH: &str = "Projetos/Roteiro v0.7.md";

fn notes() -> TempDir {
    vault(&[
        (PATH, "# R\n"),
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

#[gpui_kit::test]
fn manual_save_with_dirty_text_asks_first(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, PATH);
    click_text(&shell, cx, "R", Modifiers::default());
    type_text(cx, "x");
    type_title(cx, "Outro nome");
    keys(cx, "enter");
    assert!(has_dialog(cx));
    assert!(dir.path().join(PATH).exists());
}
