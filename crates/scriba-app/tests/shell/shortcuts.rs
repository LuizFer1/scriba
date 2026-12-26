//! A página Atalhos com um plugin desligado.

use super::disabled_file::click;
use super::plugins::{turn, with_plugin_off};
use super::settings_search::{settings_state, shows};
use super::*;

/// A posição de Atalhos no menu das configurações.
const KEYBOARD: usize = 7;

/// Busca desligada, com o atalho dela personalizado, e a página Atalhos aberta.
fn open_keyboard<'a>(
    cx: &'a mut TestAppContext,
    dir: &TempDir,
) -> (Shell, &'a mut VisualTestContext) {
    let mut settings = with_plugin_off("search");
    settings
        .keybindings
        .insert("view.search".to_owned(), "ctrl-alt-k".to_owned());
    let (shell, cx) = open(cx, settings, dir.path());
    let state = settings_state(&shell, cx);
    assert!(shows(&state, cx, KEYBOARD));
    (shell, cx)
}

fn keys_for(cx: &mut VisualTestContext, command: &'static str) -> Option<String> {
    cx.update(|_, cx| {
        let keymap = &cx.global::<Commands>().keymap;
        keymap.keys_for(command).map(str::to_owned)
    })
}

#[gpui_kit::test]
fn a_shortcut_taken_while_the_plugin_was_off_is_flagged(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = open_keyboard(cx, &dir);
    // Desligada a Busca, a tecla dela está livre: vai sem perguntar.
    click(cx, "keyboard-change-note.new");
    keys(cx, "ctrl-alt-k");
    assert_eq!(keys_for(cx, "note.new").as_deref(), Some("ctrl-alt-k"));

    turn(cx, "search", true);
    cx.update(|_, cx| rebind(cx));
    settle(cx);
    assert!(cx.debug_bounds("keyboard-conflict-view.search").is_some());
    assert!(cx.debug_bounds("keyboard-conflict-note.new").is_none());
    assert_eq!(keys_for(cx, "view.search"), None);
    assert_eq!(keys_for(cx, "note.new").as_deref(), Some("ctrl-alt-k"));
    cx.update(|_, cx| {
        let kept = app::settings(cx).keybindings.get("view.search");
        assert_eq!(kept.map(String::as_str), Some("ctrl-alt-k"));
    });

    // A tecla faz o comando que a ganhou por último.
    open_note(&shell, cx, "a.md");
    assert!(!has_dialog(cx));
    keys(cx, "ctrl-alt-k");
    assert!(has_dialog(cx), "o nome da nota nova");
    assert_eq!(shell.read_with(cx, |shell, _| shell.left_view()), "files");
}

#[gpui_kit::test]
fn the_shortcut_of_a_plugin_that_is_off_is_listed_dimmed(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open_keyboard(cx, &dir);
    assert!(cx.debug_bounds("keyboard-off-view.search").is_some());
    assert!(cx.debug_bounds("keyboard-off-keys-Ctrl+Alt+K").is_some());
    assert!(cx.debug_bounds("keyboard-change-view.search").is_none());

    turn(cx, "search", true);
    assert!(cx.debug_bounds("keyboard-off-view.search").is_none());
    assert!(cx.debug_bounds("keyboard-change-view.search").is_some());
    assert!(cx.debug_bounds("keyboard-conflict-view.search").is_none());
    assert_eq!(keys_for(cx, "view.search").as_deref(), Some("ctrl-alt-k"));
}
