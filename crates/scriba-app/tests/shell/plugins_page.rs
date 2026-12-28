//! A página Plugins com os dezoito: os grupos, a etiqueta de quem precisa de outro
//! e as relações do cartão.

use scriba_app::plugins::{Group, choose, is_new, is_on, listed, profile};

use super::disabled_file::click;
use super::plugins::turn;
use super::settings_search::open_plugins;
use super::*;

/// As linhas da página, de cima para baixo.
const ROWS: [&str; 18] = [
    "plugin-row-search",
    "plugin-row-tags",
    "plugin-row-backlinks",
    "plugin-row-outline",
    "plugin-row-outgoing",
    "plugin-row-daily",
    "plugin-row-graph",
    "plugin-row-bases",
    "plugin-row-mermaid",
    "plugin-row-audio",
    "plugin-row-draw",
    "plugin-row-tasks",
    "plugin-row-calendar",
    "plugin-row-tracking",
    "plugin-row-timers",
    "plugin-row-git",
    "plugin-row-export",
    "plugin-row-agents",
];

#[gpui_kit::test]
fn the_catalogue_lists_the_eighteen_in_their_groups(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    let all: Vec<(&str, Group)> = cx.update(|_, cx| {
        let all = listed(cx).into_iter();
        all.map(|(id, about)| (id, about.group)).collect()
    });
    let ids: Vec<String> = all
        .iter()
        .map(|(id, _)| format!("plugin-row-{id}"))
        .collect();
    assert_eq!(ids, ROWS);
    let groups: Vec<Group> = all.into_iter().map(|(_, group)| group).collect();
    assert_eq!(groups[..11], [Group::Notes; 11]);
    assert_eq!(groups[11..15], [Group::Time; 4]);
    assert_eq!(groups[15..], [Group::Outside; 3]);

    let tops: Vec<f32> = ROWS
        .into_iter()
        .map(|row| f32::from(cx.debug_bounds(row).expect(row).origin.y))
        .collect();
    assert!(tops.is_sorted(), "{tops:?}");
    // Entre dois grupos cabe o título do de baixo.
    for first in [11, 15] {
        let gap = tops[first] - tops[first - 1];
        assert!(gap > tops[first - 1] - tops[first - 2], "{tops:?}");
    }
    // Sem escolha gravada, Mermaid, áudio, Quadro e Git são o que chegou numa atualização.
    assert!(cx.debug_bounds("plugins-count-14-18").is_some());
    cx.update(|_, cx| {
        let full = profile(cx, true);
        choose(cx, &full);
    });
    settle(cx);
    assert!(cx.debug_bounds("plugins-count-17-18").is_some());
}

#[gpui_kit::test]
fn only_who_needs_another_has_the_label(cx: &mut TestAppContext) {
    const LABELS: [&str; 18] = [
        "plugin-needs-search",
        "plugin-needs-tags",
        "plugin-needs-backlinks",
        "plugin-needs-outline",
        "plugin-needs-outgoing",
        "plugin-needs-daily",
        "plugin-needs-graph",
        "plugin-needs-bases",
        "plugin-needs-mermaid",
        "plugin-needs-audio",
        "plugin-needs-draw",
        "plugin-needs-tasks",
        "plugin-needs-calendar",
        "plugin-needs-tracking",
        "plugin-needs-timers",
        "plugin-needs-git",
        "plugin-needs-export",
        "plugin-needs-agents",
    ];
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    for label in LABELS {
        let shown = cx.debug_bounds(label).is_some();
        assert_eq!(shown, label == "plugin-needs-tracking", "{label}");
    }
    // Desligado, continua precisando.
    turn(cx, "tasks", false);
    assert!(cx.debug_bounds("plugin-needs-tracking").is_some());
}

#[gpui_kit::test]
fn a_relation_says_whether_the_other_plugin_is_on(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    // Sem relações, o cartão não tem a seção.
    assert!(cx.debug_bounds("plugin-with-tasks-on").is_none());
    click(cx, "plugin-row-tasks");
    assert!(cx.debug_bounds("plugin-with-tracking-on").is_some());
    assert!(cx.debug_bounds("plugin-with-calendar-on").is_some());

    turn(cx, "tracking", false);
    assert!(cx.debug_bounds("plugin-with-tracking-on").is_none());
    assert!(cx.debug_bounds("plugin-with-tracking-off").is_some());
    assert!(cx.debug_bounds("plugin-with-calendar-on").is_some());

    turn(cx, "tracking", true);
    assert!(cx.debug_bounds("plugin-with-tracking-on").is_some());
}

#[gpui_kit::test]
fn every_plugin_has_its_texts(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    let all = cx.update(|_, cx| listed(cx));
    for (id, about) in &all {
        let own = ["title", "summary", "about", "off"].map(|part| format!("plugin.{id}.{part}"));
        let brought = about.brings.iter().map(|item| item.key.to_owned());
        let related = about.with.iter().map(|with| with.key.to_owned());
        for key in own.into_iter().chain(brought).chain(related) {
            for lang in Lang::ALL {
                let text = t_in(lang, &key);
                assert!(!text.trim().is_empty() && text.as_ref() != key, "{key}");
            }
        }
        for with in about.with {
            let known = all.iter().any(|(other, _)| *other == with.id);
            assert!(known && with.id != *id, "{id} com {}", with.id);
        }
    }
}

fn asking(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_dialog(cx))
}

fn saved(cx: &mut VisualTestContext) -> Vec<(String, bool)> {
    cx.update(|_, cx| app::settings(cx).plugins.clone().into_iter().collect())
}

#[gpui_kit::test]
fn turning_off_what_another_needs_asks_first(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    click(cx, "plugin-switch-tasks");
    assert!(asking(cx));
    assert!(cx.debug_bounds("plugin-ask").is_some());

    // O desenho: 20 px de margem e 1 px de borda dos quatro lados.
    let outer = cx.debug_bounds("dialog-0").expect("dialog");
    let inner = cx.debug_bounds("plugin-ask").expect("body");
    let insets = [
        inner.left() - outer.left(),
        outer.right() - inner.right(),
        inner.top() - outer.top(),
        outer.bottom() - inner.bottom(),
    ];
    assert_eq!(insets.map(f32::from), [21.; 4]);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!asking(cx));
    assert!(saved(cx).is_empty());

    click(cx, "plugin-switch-tasks");
    click(cx, "plugin-ask-cancel");
    assert!(!asking(cx));
    assert!(saved(cx).is_empty());
    assert!(cx.debug_bounds("plugins-count-14-18").is_some());

    click(cx, "plugin-switch-tasks");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(!asking(cx));
    let off = [("tasks", false), ("tracking", false)].map(|(id, on)| (id.to_owned(), on));
    assert_eq!(saved(cx), off);
}

#[gpui_kit::test]
fn turning_off_what_nothing_needs_does_not_ask(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    click(cx, "plugin-switch-tracking");
    assert!(!asking(cx));
    assert_eq!(saved(cx), [("tracking".to_owned(), false)]);
}

#[gpui_kit::test]
fn turning_on_with_what_it_needs_says_so(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    let notices =
        |cx: &mut VisualTestContext| cx.update(|window, cx| window.notifications(cx).len());
    turn(cx, "tasks", false);
    click(cx, "plugin-switch-tracking");
    assert!(!asking(cx));
    assert_eq!(notices(cx), 1);
    assert!(cx.debug_bounds("plugins-count-14-18").is_some());

    // Sem nada para ligar junto, não há aviso.
    click(cx, "plugin-switch-graph");
    click(cx, "plugin-switch-graph");
    assert_eq!(notices(cx), 1);
}

#[gpui_kit::test]
fn who_updates_keeps_the_fourteen_on_and_the_newer_off(cx: &mut TestAppContext) {
    // A 0.2.1 não grava escolha; a 0.2.5 grava os catorze na primeira abertura.
    let ids: Vec<&str> = ROWS
        .iter()
        .map(|row| row.trim_start_matches("plugin-row-"))
        .filter(|id| !["mermaid", "audio", "draw", "git"].contains(id))
        .collect();
    let chosen: Vec<String> = ids.iter().map(|id| format!("\"{id}\":true")).collect();
    let chosen = chosen.join(",");
    let files = [
        include_str!("../../../scriba-shell/src/settings/fixtures/settings-0.2.1.json").to_owned(),
        format!("{{\"plugins\":{{{chosen}}}}}"),
    ];
    let config = vault(&[]);
    let dir = vault(&[]);
    let [old, recent] = files.map(|file| {
        std::fs::write(config.path().join("settings.json"), file).unwrap();
        Settings::load(config.path())
    });
    assert!(old.plugins.is_empty());
    assert_eq!(recent.plugins.len(), 14);
    let (_shell, cx) = open(cx, old, dir.path());
    for settings in [None, Some(recent)] {
        cx.update(|_, cx| {
            if let Some(settings) = settings {
                app::update_settings(cx, |current| current.plugins = settings.plugins);
            }
            assert!(ids.iter().all(|id| is_on(cx, id) && !is_new(cx, id)));
            for id in ["mermaid", "audio", "draw", "git"] {
                assert!(!is_on(cx, id) && is_new(cx, id), "{id}");
            }
        });
    }
}
