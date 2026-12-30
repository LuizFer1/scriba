//! A página de opções que o manifesto de um plugin descreve.

use scriba_app::plugins::{turn_off, turn_on};
use scriba_app::settings_page::SettingsView;
use serde_json::{Value, json};

use super::blocks::{MIRROR, click, mirror_with, note, open_with, shown, wait_for};
use super::*;

fn mirror() -> Config {
    let contributes = r#""blocks": ["espelho"], "options": [
        {"id": "nome", "type": "text", "default": "Ana", "title": {"en": "Name"}},
        {"id": "taxa", "type": "number", "default": 2, "title": {"en": "Rate"}},
        {"id": "aviso", "type": "toggle", "default": false, "title": {"en": "Warn"}},
        {"id": "cor", "type": "choice", "default": "a", "title": {"en": "Color"}, "choices": [
            {"value": "a", "title": {"en": "Azul"}}, {"value": "v", "title": {"en": "Verde"}}
        ]}
    ]"#;
    mirror_with("", contributes)
}

fn has(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

/// Passa pelas páginas até a que mostra `selector`, e volta à nota.
fn open_page(shell: &Shell, cx: &mut VisualTestContext, selector: &'static str) -> bool {
    run_from_palette(cx, "cmd.settings");
    let view = cx.update(|window, cx| shell.update(cx, |w, cx| w.view("settings", window, cx)));
    let view = view.unwrap().downcast::<SettingsView>().ok().unwrap();
    (0..25).any(|page| {
        cx.update(|_, cx| view.update(cx, |view, cx| view.select(page, cx)));
        settle(cx);
        has(cx, selector)
    })
}

fn retype(cx: &mut VisualTestContext, selector: &'static str, text: &str) {
    click(cx, selector);
    keys(cx, "ctrl-a");
    type_text(cx, text);
    settle(cx);
}

/// O texto do campo.
fn copied(cx: &mut VisualTestContext, selector: &'static str) -> String {
    click(cx, selector);
    keys(cx, "ctrl-a");
    keys(cx, "ctrl-c");
    cx.read_from_clipboard().unwrap().text().unwrap()
}

/// O que o plugin recebe.
fn received(cx: &mut VisualTestContext) -> Value {
    let block = scriba_plugin_api::Block::new(MIRROR, "opções");
    let reply = call(cx, MIRROR, Message::Block(block)).unwrap();
    let content = serde_json::to_value(reply.content).unwrap();
    serde_json::from_str(content["parts"][0]["text"].as_str().unwrap()).unwrap()
}

/// O que ficou gravado das opções dele.
fn stored(config: &Config) -> Value {
    let options = &Records::load(config.dir.path()).plugins[MIRROR].options;
    serde_json::to_value(options).unwrap()
}

#[gpui_kit::test]
fn each_kind_of_option_reaches_the_plugin(cx: &mut TestAppContext) {
    let config = mirror();
    let (_dir, shell, cx) = open_with(&config, cx, &[("a.md", "a")]);
    let start = json!({"nome": "Ana", "taxa": 2, "aviso": false, "cor": "a"});
    assert_eq!(received(cx), start);
    assert!(open_page(&shell, cx, "plugin-option-nome"));
    retype(cx, "plugin-option-nome", "Bia");
    retype(cx, "plugin-option-taxa", "1,5");
    click(cx, "plugin-option-aviso");
    click(cx, "plugin-option-cor");
    keys(cx, "down");
    keys(cx, "down");
    keys(cx, "enter");
    settle(cx);
    let chosen = json!({"nome": "Bia", "taxa": 1.5, "aviso": true, "cor": "v"});
    assert_eq!(received(cx), chosen);
    assert_eq!(stored(&config), chosen);
}

#[gpui_kit::test]
fn the_default_is_not_stored(cx: &mut TestAppContext) {
    let config = mirror();
    let (_dir, shell, cx) = open_with(&config, cx, &[("a.md", "a")]);
    assert!(open_page(&shell, cx, "plugin-option-aviso"));
    click(cx, "plugin-option-aviso");
    retype(cx, "plugin-option-taxa", "7");
    assert_eq!(stored(&config), json!({"aviso": true, "taxa": 7}));
    click(cx, "plugin-option-aviso");
    retype(cx, "plugin-option-taxa", "2");
    assert_eq!(stored(&config), json!({}));
}

#[gpui_kit::test]
fn what_is_not_a_number_changes_nothing(cx: &mut TestAppContext) {
    let config = mirror();
    let (_dir, shell, cx) = open_with(&config, cx, &[("a.md", "a")]);
    // Só uma janela ativa avisa que um campo perdeu o foco.
    cx.update(|window, _| window.activate_window());
    assert!(open_page(&shell, cx, "plugin-option-taxa"));
    retype(cx, "plugin-option-taxa", "12");
    retype(cx, "plugin-option-taxa", "x");
    assert_eq!(received(cx)["taxa"], 12);
    // Quem sai do campo vê o que vale.
    click(cx, "plugin-option-nome");
    assert_eq!(copied(cx, "plugin-option-taxa"), "12");
}

#[gpui_kit::test]
fn an_option_draws_the_block_again(cx: &mut TestAppContext) {
    let text = note(MIRROR, "opções");
    let (_dir, shell, cx) = open_with(&mirror(), cx, &[("a.md", &text)]);
    wait_for(&shell, cx, r#""aviso":false"#);
    assert!(open_page(&shell, cx, "plugin-option-aviso"));
    click(cx, "plugin-option-aviso");
    testing::open_note(&shell, cx, "a.md");
    cx.executor().advance_clock(Duration::from_millis(300));
    wait_for(&shell, cx, r#""aviso":true"#);
    assert!(!shown(&shell, cx).contains("false"));
}

#[gpui_kit::test]
fn the_page_is_there_only_with_the_plugin_on(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(), cx, &[("a.md", "a")]);
    cx.update(|_, cx| turn_off(cx, "community.espelho"));
    settle(cx);
    assert!(!open_page(&shell, cx, "plugin-option-nome"));
    cx.update(|_, cx| turn_on(cx, "community.espelho"));
    settle(cx);
    assert!(open_page(&shell, cx, "plugin-option-nome"));
}
