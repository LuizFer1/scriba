//! Plugins que precisam de outros: `high` precisa de `mid`, que precisa de `low`.

use std::collections::BTreeMap;

use gpui_kit::assets::IconName;
use scriba_shell::plugins::{
    About, Group, Plugin, Question, choose, chosen, is_on, needed_by, question, turn_off, turn_on,
};

use super::lifecycle::plugin;
use super::*;

fn asks(title: &'static str) -> Option<Question> {
    Some(Question {
        title: title.into(),
        text: "x".into(),
        ok: "ok".into(),
        strong: None,
        other: None,
    })
}

/// Um que está na página Plugins: só esses são uma escolha.
fn listed(id: &'static str) -> Plugin {
    Plugin {
        about: Some(About {
            icon: IconName::Puzzle,
            group: Group::Notes,
            order: 0,
            brings: &[],
            with: &[],
        }),
        ..plugin(id, |_| {})
    }
}

fn init_chain(cx: &mut App, settings: Settings, dir: Option<PathBuf>) {
    let plugins = [
        listed("low"),
        Plugin {
            needs: &["low"],
            ..listed("mid")
        },
        Plugin {
            needs: &["mid"],
            ask: Some(|_| asks("high")),
            ..listed("high")
        },
        plugin("hidden", |_| {}),
    ];
    app::init(cx, settings, dir, &plugins);
}

fn choices(all: &[(&str, bool)]) -> BTreeMap<String, bool> {
    all.iter().map(|&(id, on)| (id.to_owned(), on)).collect()
}

fn open_chain<'a>(
    cx: &'a mut TestAppContext,
    set: &[(&str, bool)],
) -> (TempDir, &'a mut VisualTestContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let settings = Settings {
        plugins: choices(set),
        ..Settings::default()
    };
    let (_shell, cx) = testing::open(cx, init_chain, settings, dir.path());
    (dir, cx)
}

fn on(cx: &mut VisualTestContext) -> Vec<&'static str> {
    cx.update(|_, cx| {
        ["low", "mid", "high"]
            .into_iter()
            .filter(|id| is_on(cx, id))
            .collect()
    })
}

fn saved(cx: &mut VisualTestContext) -> BTreeMap<String, bool> {
    cx.update(|_, cx| app::settings(cx).plugins.clone())
}

#[gpui_kit::test]
fn what_needs_a_plugin_that_is_off_is_off_and_keeps_the_choice(cx: &mut TestAppContext) {
    let set = [("low", false), ("high", true)];
    let (_dir, cx) = open_chain(cx, &set);
    assert!(on(cx).is_empty());
    assert!(cx.update(|_, cx| chosen(cx, "high") && chosen(cx, "mid")));
    assert_eq!(saved(cx), choices(&set));
}

#[gpui_kit::test]
fn turning_the_bottom_off_takes_the_ones_above(cx: &mut TestAppContext) {
    let (_dir, cx) = open_chain(cx, &[]);
    assert_eq!(cx.update(|_, cx| needed_by(cx, "low")), ["mid", "high"]);
    cx.update(|_, cx| turn_off(cx, "low"));
    assert!(on(cx).is_empty());
    let off = [("low", false), ("mid", false), ("high", false)];
    assert_eq!(saved(cx), choices(&off));
    assert!(cx.update(|_, cx| needed_by(cx, "low")).is_empty());
}

#[gpui_kit::test]
fn turning_the_top_on_brings_what_it_needs(cx: &mut TestAppContext) {
    let (_dir, cx) = open_chain(cx, &[("low", false), ("mid", false), ("high", false)]);
    assert_eq!(cx.update(|_, cx| turn_on(cx, "high")), ["low", "mid"]);
    assert_eq!(on(cx), ["low", "mid", "high"]);
    assert!(cx.update(|_, cx| turn_on(cx, "high")).is_empty());
}

#[gpui_kit::test]
fn the_first_choice_saves_every_plugin_with_what_it_needs(cx: &mut TestAppContext) {
    let (_dir, cx) = open_chain(cx, &[]);
    cx.update(|_, cx| app::update_settings(cx, |settings| settings.choose_plugins = true));
    let picked = choices(&[("low", false), ("high", true)]);
    cx.update(|_, cx| choose(cx, &picked));
    let all = [("low", true), ("mid", true), ("high", true)];
    assert_eq!(saved(cx), choices(&all));
    assert!(!cx.update(|_, cx| app::settings(cx).choose_plugins));
}

#[gpui_kit::test]
fn switching_a_plugin_answers_the_first_question(cx: &mut TestAppContext) {
    let (_dir, cx) = open_chain(cx, &[]);
    for turn in [turn_off, |cx: &mut App, id: &str| drop(turn_on(cx, id))] {
        cx.update(|_, cx| app::update_settings(cx, |settings| settings.choose_plugins = true));
        cx.update(|_, cx| turn(cx, "high"));
        assert!(!cx.update(|_, cx| app::settings(cx).choose_plugins));
    }
}

#[gpui_kit::test]
fn the_question_is_of_who_goes_along(cx: &mut TestAppContext) {
    let (_dir, cx) = open_chain(cx, &[]);
    let title = |cx: &mut VisualTestContext, id| {
        cx.update(|_, cx| question(cx, id).map(|question| question.title.to_string()))
    };
    assert_eq!(title(cx, "low").as_deref(), Some("high"));
    assert_eq!(title(cx, "high").as_deref(), Some("high"));
    cx.update(|_, cx| turn_off(cx, "high"));
    assert_eq!(title(cx, "low"), None);
}
