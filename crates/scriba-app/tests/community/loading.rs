//! Ler os instalados ao abrir: só o que a pessoa liberou, aceitou e ligou.

use scriba_app::commands::shell::Commands;
use scriba_app::i18n::t;
use scriba_app::plugins::{turn_off, turn_on};
use scriba_community::LoadError;
use scriba_plugin_api::Block;

use super::*;

const READING: &str = "tempo-de-leitura";
const RANDOM: &str = "nota-ao-acaso";

fn block(body: &str) -> Message {
    Message::Block(Block::new("leitura", body))
}

fn loaded(cx: &mut VisualTestContext, id: &str) -> bool {
    plugins(cx).read_with(cx, |community, _| community.loaded(id).is_some())
}

fn has_command(cx: &mut VisualTestContext, id: &str) -> bool {
    cx.update(|_, cx| cx.global::<Commands>().registry.get(id).is_some())
}

#[gpui_kit::test]
fn nothing_loads_before_the_person_allows_it(cx: &mut TestAppContext) {
    let vault = vault(&[("a.md", "x")]);
    let mut config = Config::with(&[RANDOM]);
    config.records.allowed = false;
    let (_shell, cx) = config.open(cx, vault.path());
    assert!(!loaded(cx, RANDOM));
    assert!(!has_command(cx, "community.nota-ao-acaso.open"));
    assert_eq!(call(cx, RANDOM, Message::Status), Err(Failure::Stopped));
}

#[gpui_kit::test]
fn an_accepted_plugin_joins_and_answers(cx: &mut TestAppContext) {
    let vault = vault(&[("a.md", "x")]);
    let (_shell, cx) = Config::with(&[READING, RANDOM]).open(cx, vault.path());
    until(cx, |cx| loaded(cx, READING) && loaded(cx, RANDOM));
    assert!(has_command(cx, "community.nota-ao-acaso.open"));
    let title = cx.update(|_, _| t("plugin.community.nota-ao-acaso.title"));
    assert_eq!(title, "Nota ao acaso");
    let reply = call(cx, READING, block("uma duas três")).unwrap();
    let shown = serde_json::to_value(reply).unwrap();
    assert_eq!(
        shown["content"]["parts"][0]["text"],
        "**1 min** de leitura · 3 palavras"
    );
}

#[gpui_kit::test]
fn a_plugin_that_now_asks_for_more_stays_out(cx: &mut TestAppContext) {
    let vault = vault(&[("a.md", "x")]);
    let config = Config::with(&[RANDOM]);
    let manifest = config.folder(RANDOM).join("manifest.json");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, text.replace("notes:read", "notes:write")).unwrap();
    let (_shell, cx) = config.open(cx, vault.path());
    let community = plugins(cx);
    until(cx, |cx| {
        community.read_with(cx, |community, _| {
            matches!(community.refused(RANDOM), Some(LoadError::Asks(_)))
        })
    });
    assert!(!has_command(cx, "community.nota-ao-acaso.open"));
}

#[gpui_kit::test]
fn a_plugin_that_is_off_does_not_run(cx: &mut TestAppContext) {
    let vault = vault(&[("a.md", "x")]);
    let mut config = Config::with(&[READING]);
    config.on.clear();
    let (_shell, cx) = config.open(cx, vault.path());
    until(cx, |cx| loaded(cx, READING));
    assert_eq!(call(cx, READING, block("x")), Err(Failure::Stopped));
    cx.update(|_, cx| turn_on(cx, "community.tempo-de-leitura"));
    assert!(call(cx, READING, block("x")).is_ok());
    let running = |cx: &mut VisualTestContext| {
        let community = plugins(cx);
        community.read_with(cx, |community, _| {
            community.loaded(READING).unwrap().is_running()
        })
    };
    assert!(running(cx));
    cx.update(|_, cx| turn_off(cx, "community.tempo-de-leitura"));
    settle(cx);
    assert!(!running(cx));
    assert_eq!(call(cx, READING, block("x")), Err(Failure::Stopped));
}
