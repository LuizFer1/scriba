//! A página Plugins com os onze: os grupos, a etiqueta de quem precisa de outro
//! e as relações do cartão.

use scriba_app::plugins::{Group, listed};

use super::disabled_file::click;
use super::plugins::turn;
use super::settings_search::open_plugins;
use super::*;

/// As linhas da página, de cima para baixo.
const ROWS: [&str; 11] = [
    "plugin-row-search",
    "plugin-row-tags",
    "plugin-row-backlinks",
    "plugin-row-outline",
    "plugin-row-outgoing",
    "plugin-row-graph",
    "plugin-row-bases",
    "plugin-row-tasks",
    "plugin-row-calendar",
    "plugin-row-tracking",
    "plugin-row-timers",
];

#[gpui_kit::test]
fn the_catalogue_lists_the_eleven_in_their_groups(cx: &mut TestAppContext) {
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
    assert_eq!(groups[..7], [Group::Notes; 7]);
    assert_eq!(groups[7..], [Group::Time; 4]);

    let tops: Vec<f32> = ROWS
        .into_iter()
        .map(|row| f32::from(cx.debug_bounds(row).expect(row).origin.y))
        .collect();
    assert!(tops.is_sorted(), "{tops:?}");
    // Entre os grupos cabe o título do segundo.
    assert!(tops[7] - tops[6] > tops[6] - tops[5], "{tops:?}");
}

#[gpui_kit::test]
fn only_who_needs_another_has_the_label(cx: &mut TestAppContext) {
    const LABELS: [&str; 11] = [
        "plugin-needs-search",
        "plugin-needs-tags",
        "plugin-needs-backlinks",
        "plugin-needs-outline",
        "plugin-needs-outgoing",
        "plugin-needs-graph",
        "plugin-needs-bases",
        "plugin-needs-tasks",
        "plugin-needs-calendar",
        "plugin-needs-tracking",
        "plugin-needs-timers",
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
