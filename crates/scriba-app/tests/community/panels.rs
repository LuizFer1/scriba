//! Os painéis e as abas que um plugin desenha.

use scriba_app::plugins::turn_off;
use scriba_plugin_community::PanelView;

use super::blocks::{MIRROR, click, mirror_with, open_with, pause};
use super::*;

const SIDE: &str = "community.espelho.lado";
const TAB: &str = "community.espelho.folha";
const LEFT: &str = "community.espelho.canto";
const WORDS: &str = "community.palavras-repetidas.words";

fn mirror(permissions: &str) -> Config {
    let panels = r#""panels": [
        {"id": "lado", "title": {"en": "Painel de lado"}, "place": "right"},
        {"id": "folha", "title": {"en": "Uma folha"}, "place": "tab"},
        {"id": "canto", "title": {"en": "Um canto"}, "place": "left"}
    ]"#;
    mirror_with(permissions, panels)
}

fn panel<T>(
    shell: &Shell,
    cx: &mut VisualTestContext,
    id: &str,
    read: impl FnOnce(&PanelView, &App) -> T,
) -> Option<T> {
    shell.read_with(cx, |shell, cx| {
        Some(read(shell.panel::<PanelView>(id)?.read(cx), cx))
    })
}

fn shown(shell: &Shell, cx: &mut VisualTestContext, id: &str) -> String {
    let texts = panel(shell, cx, id, |panel, cx| {
        panel.content(cx).read(cx).texts(cx).join("|")
    });
    texts.unwrap_or_default()
}

fn wait_for(shell: &Shell, cx: &mut VisualTestContext, id: &str, text: &str) {
    until(cx, |cx| shown(shell, cx, id).contains(text));
}

#[gpui_kit::test]
fn a_panel_opens_from_the_palette_and_follows_the_note_in_focus(cx: &mut TestAppContext) {
    let config = mirror("\"notes:read\"");
    let (_dir, shell, cx) = open_with(&config, cx, &[("a.md", "a"), ("b.md", "b")]);
    run_from_palette(cx, SIDE);
    wait_for(&shell, cx, SIDE, "lado a.md #1");
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.open_right_view()),
        Some(SIDE)
    );
    // Sem nada de novo, não pede de novo.
    pause(cx);
    assert!(shown(&shell, cx, SIDE).contains("#1"));
    testing::open_note(&shell, cx, "b.md");
    pause(cx);
    wait_for(&shell, cx, SIDE, "lado b.md #2");
}

#[gpui_kit::test]
fn a_panel_without_the_permission_does_not_learn_the_note(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &[("a.md", "a")]);
    run_from_palette(cx, SIDE);
    wait_for(&shell, cx, SIDE, "lado nenhuma #1");
}

#[gpui_kit::test]
fn a_tab_keeps_the_note_that_was_in_focus(cx: &mut TestAppContext) {
    let config = mirror("\"notes:read\"");
    let (_dir, shell, cx) = open_with(&config, cx, &[("a.md", "a")]);
    run_from_palette(cx, TAB);
    wait_for(&shell, cx, TAB, "folha a.md #1");
}

#[gpui_kit::test]
fn a_panel_on_the_left_has_a_button_on_the_rail(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &[("a.md", "a")]);
    click(cx, "rail-community.espelho.canto");
    wait_for(&shell, cx, LEFT, "canto nenhuma #1");
}

#[gpui_kit::test]
fn a_button_in_a_panel_reaches_the_plugin(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &[("a.md", "a")]);
    run_from_palette(cx, SIDE);
    wait_for(&shell, cx, SIDE, "#1");
    settle(cx);
    click(cx, "plugin-button-usar");
    wait_for(&shell, cx, SIDE, "lado|usar=null");
}

#[gpui_kit::test]
fn a_panel_that_fails_can_be_tried_again(cx: &mut TestAppContext) {
    let config = mirror("\"notes:read\"");
    let (_dir, shell, cx) = open_with(&config, cx, &[("panic.md", "a"), ("b.md", "b")]);
    run_from_palette(cx, SIDE);
    let problem =
        |cx: &mut VisualTestContext| panel(&shell, cx, SIDE, |it, cx| it.problem(cx)).flatten();
    until(cx, |cx| problem(cx).is_some());
    settle(cx);
    // Tentar de novo responde outra vez, também com uma falha.
    click(cx, "plugin-retry");
    until(cx, |cx| problem(cx).is_some());
    testing::open_note(&shell, cx, "b.md");
    pause(cx);
    wait_for(&shell, cx, SIDE, "lado b.md");
    assert_eq!(problem(cx), None);
}

#[gpui_kit::test]
fn a_plugin_turned_off_takes_its_panels_away(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &[("a.md", "a")]);
    run_from_palette(cx, SIDE);
    wait_for(&shell, cx, SIDE, "#1");
    cx.update(|_, cx| turn_off(cx, &format!("community.{MIRROR}")));
    settle(cx);
    assert!(panel(&shell, cx, SIDE, |_, _| ()).is_none());
    assert_ne!(
        shell.read_with(cx, |shell, _| shell.open_right_view()),
        Some(SIDE)
    );
}

#[gpui_kit::test]
fn the_repeated_words_follow_what_is_written(cx: &mut TestAppContext) {
    let config = Config::with(&["palavras-repetidas"]);
    let notes = [("a.md", "Bolo de cenoura. Bolo de milho com cenoura e bolo.")];
    let (_dir, shell, cx) = open_with(&config, cx, &notes);
    run_from_palette(cx, WORDS);
    wait_for(&shell, cx, WORDS, "bolo\ncenoura");
    on_shell(&shell, cx, |shell, window, cx| {
        let text = |_: &str| "milho milho milho bolo bolo".to_owned();
        let path = vault_path("a.md");
        shell.edit_note(&path, text, window, cx).unwrap();
    });
    until(cx, |cx| {
        pause(cx);
        shown(&shell, cx, WORDS).contains("milho\nbolo")
    });
}

/// O botão do menu ocupa um espaço que era das abas do Scriba: elas encolhem.
#[gpui_kit::test]
fn the_official_tabs_make_room_for_the_menu(cx: &mut TestAppContext) {
    let config = mirror("");
    let (_dir, shell, cx) = open_with(&config, cx, &[("a.md", "a")]);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_view("outline", window, cx));
    });
    settle(cx);
    let tabs = |cx: &mut VisualTestContext| {
        let first = cx.debug_bounds("right-outline").unwrap();
        let last = cx.debug_bounds("right-pomodoro").unwrap();
        last.right() - first.left()
    };
    let beside = tabs(cx);
    cx.update(|_, cx| turn_off(cx, "community.espelho"));
    settle(cx);
    assert!(cx.debug_bounds("right-guests").is_none());
    assert!(tabs(cx) - beside > gpui_kit::px(28.), "o lado do botão");
}
