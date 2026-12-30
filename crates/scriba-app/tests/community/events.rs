//! O que faz um plugin agir fora de um bloco: ligar, um comando, uma nota
//! gravada e o indicador na barra.

use gpui_kit::Focusable as _;
use scriba_app::plugins::{is_on, turn_on};
use scriba_app::single_instance::Request;
use serde_json::json;

use super::blocks::{MIRROR, mirror, mirror_with, note, open_with, shown, wait_for};
use super::*;

const RANDOM: &str = "nota-ao-acaso";
const NOTES: &str = "\"notes:write\"";

fn has(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn type_at_the_end(shell: &Shell, cx: &mut VisualTestContext, text: &str) {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.update(|window, cx| {
        window.focus(&editor.focus_handle(cx), cx);
        editor.update(cx, |editor, cx| {
            let end = editor.text().len();
            editor.select(end..end, cx);
        });
    });
    type_text(cx, text);
}

#[gpui_kit::test]
fn a_command_opens_a_note_from_the_palette_and_by_its_keys(cx: &mut TestAppContext) {
    let config = Config::with(&[RANDOM]);
    let (_dir, shell, cx) = open_with(&config, cx, &[("a.md", "a"), ("b.md", "b")]);
    run_from_palette(cx, "community.nota-ao-acaso.open");
    until(cx, |cx| active(&shell, cx).as_deref() == Some("b.md"));
    keys(cx, "ctrl-alt-j");
    until(cx, |cx| active(&shell, cx).as_deref() == Some("a.md"));
}

#[gpui_kit::test]
fn a_notice_carries_the_name_of_the_plugin(cx: &mut TestAppContext) {
    let config = Config::with(&[RANDOM]);
    let (_dir, _shell, cx) = open_with(&config, cx, &[("a.md", "a")]);
    run_from_palette(cx, "community.nota-ao-acaso.open");
    until(cx, |cx| has(cx, "plugin-notice-Nota ao acaso"));
    assert!(has(cx, "plugin-notice-Não há outra nota neste vault."));
}

#[gpui_kit::test]
fn the_status_follows_the_notes(cx: &mut TestAppContext) {
    let config = Config::with(&[RANDOM]);
    let (_dir, shell, cx) = open_with(&config, cx, &[("a.md", "a"), ("b.md", "b")]);
    until(cx, |cx| has(cx, "plugin-status-2 notas"));
    let path = vault_path("c.md");
    on_shell(&shell, cx, |shell, _, cx| {
        shell.create_note(&path, "c", cx).unwrap();
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    until(cx, |cx| has(cx, "plugin-status-3 notas"));
    cx.update(|_, cx| scriba_app::plugins::turn_off(cx, "community.nota-ao-acaso"));
    settle(cx);
    assert!(!has(cx, "plugin-status-3 notas"));
}

#[gpui_kit::test]
fn a_saved_note_is_told_but_not_what_a_plugin_saved(cx: &mut TestAppContext) {
    let text = note(MIRROR, "guardado");
    let config = mirror_with(NOTES, r#""blocks": ["espelho"], "saved": true"#);
    let (dir, shell, cx) = open_with(&config, cx, &[("nota.md", &text)]);
    // Ligou uma vez, e nada foi gravado ainda.
    wait_for(&shell, cx, "[1,null]");
    type_at_the_end(&shell, cx, "x");
    cx.executor().advance_clock(Duration::from_secs(3));
    until(cx, |_| dir.path().join("eco-nota.md").exists());
    std::thread::sleep(Duration::from_millis(100));
    settle(cx);
    assert!(!dir.path().join("eco-eco-nota.md").exists());
    type_at_the_end(&shell, cx, "y");
    until(cx, |cx| {
        cx.executor().advance_clock(Duration::from_millis(300));
        shown(&shell, cx).contains(r#"[1,["nota.md""#)
    });
    assert!(!shown(&shell, cx).contains("eco"));
}

/// Iniciado antes, ele seria interrompido no meio e iniciado de novo.
#[gpui_kit::test]
fn a_plugin_starts_when_a_vault_opens(cx: &mut TestAppContext) {
    let config = mirror("");
    let settings = config.settings();
    let (shell, cx) = testing::launch_with(cx, init, settings, Request::Activate);
    let running = |cx: &mut VisualTestContext| {
        plugins(cx).read_with(cx, |it, _| Some(it.loaded(MIRROR)?.is_running()))
    };
    until(cx, |cx| running(cx).is_some());
    assert_eq!(running(cx), Some(false));
    let dir = vault(&[("nota.md", &note(MIRROR, "guardado"))]);
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_external(dir.path(), window, cx)
    });
    settle(cx);
    testing::open_note(&shell, cx, "nota.md");
    wait_for(&shell, cx, "[1,null]");
}

#[gpui_kit::test]
fn who_did_not_ask_is_not_told(cx: &mut TestAppContext) {
    let text = note(MIRROR, "guardado");
    let (_dir, shell, cx) = open_with(
        &mirror_with("", r#""blocks": ["espelho"]"#),
        cx,
        &[("nota.md", &text)],
    );
    wait_for(&shell, cx, "[1,null]");
    type_at_the_end(&shell, cx, "x");
    cx.executor().advance_clock(Duration::from_secs(3));
    settle(cx);
    let content = call(
        cx,
        MIRROR,
        Message::Block(scriba_plugin_api::Block::new(MIRROR, "guardado")),
    );
    let content = serde_json::to_value(content.unwrap().content).unwrap();
    assert_eq!(content["parts"][0]["text"], "[1,null]");
}

#[gpui_kit::test]
fn a_refresh_draws_the_blocks_again(cx: &mut TestAppContext) {
    let config = mirror_with("", r#""blocks": ["espelho"]"#);
    let (_dir, shell, cx) = open_with(&config, cx, &[("nota.md", &note(MIRROR, "a"))]);
    wait_for(&shell, cx, "a #1");
    settle(cx);
    let id = json!([{"ask": "refresh"}]).to_string();
    call(cx, MIRROR, Message::Command { id }).unwrap();
    settle(cx);
    cx.executor().advance_clock(Duration::from_millis(300));
    wait_for(&shell, cx, "a #2");
}

#[gpui_kit::test]
fn a_command_that_fails_says_why(cx: &mut TestAppContext) {
    let commands = r#""commands": [{"id": "falha", "title": {"en": "Falhar"}}]"#;
    let config = mirror_with("", commands);
    let (_dir, _shell, cx) = open_with(&config, cx, &[("a.md", "a")]);
    run_from_palette(cx, "community.espelho.falha");
    until(cx, |cx| has(cx, "plugin-problem-Espelho"));
    let community = plugins(cx);
    let logged = community.read_with(cx, |community, _| {
        community.loaded(MIRROR).unwrap().log.lines()
    });
    assert!(logged.last().unwrap().text.contains("expected"));
}

#[gpui_kit::test]
fn three_failures_in_a_row_turn_the_plugin_off(cx: &mut TestAppContext) {
    let config = mirror_with("", r#""blocks": ["espelho"]"#);
    let (_dir, _shell, cx) = open_with(&config, cx, &[("a.md", "a")]);
    let draw = |cx: &mut VisualTestContext, body: &str| {
        let block = scriba_plugin_api::Block::new(MIRROR, body);
        call(cx, MIRROR, Message::Block(block))
    };
    let on = |cx: &mut VisualTestContext| cx.update(|_, cx| is_on(cx, "community.espelho"));
    for body in ["panic", "panic", "a", "panic", "panic"] {
        assert_eq!(draw(cx, body).is_ok(), body == "a");
    }
    settle(cx);
    assert!(on(cx), "uma resposta no meio zera a conta");
    draw(cx, "panic").unwrap_err();
    until(cx, |cx| !on(cx));
    settle(cx);
    assert!(has(cx, "plugin-off-Espelho foi desligado"));
    cx.update(|_, cx| turn_on(cx, "community.espelho"));
    draw(cx, "panic").unwrap_err();
    settle(cx);
    assert!(on(cx), "ligado de novo, a conta recomeça");
}
