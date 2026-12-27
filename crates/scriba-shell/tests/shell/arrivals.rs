//! Um plugin que chega numa atualização: `late` vem desligado e marcado como
//! novo até a pessoa ver a página Plugins ou escolher.

use std::collections::BTreeMap;

use gpui_kit::assets::IconName;
use scriba_shell::commands::shell::run;
use scriba_shell::plugins::{About, Group, Plugin, choose, is_new, is_on, profile};
use scriba_shell::settings_page::SettingsView;

use super::lifecycle::plugin;
use super::*;

fn listed_plugin(id: &'static str) -> Plugin {
    Plugin {
        about: Some(About {
            icon: IconName::File,
            group: Group::Notes,
            order: 0,
            brings: &[],
            with: &[],
        }),
        ..plugin(id, |_| {})
    }
}

fn init_late(cx: &mut App, settings: Settings, dir: Option<PathBuf>) {
    let plugins = [
        listed_plugin("early"),
        Plugin {
            arrives_off: true,
            ..listed_plugin("late")
        },
    ];
    app::init(cx, settings, dir, &plugins);
}

/// As configurações abertas na primeira página, que não é a Plugins.
fn open_settings<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
) -> (Shell, Entity<SettingsView>, &'a mut VisualTestContext) {
    let (shell, cx) = testing::open(cx, init_late, settings, folder);
    on_shell(&shell, cx, |w, window, cx| {
        run(w, "settings.open", window, cx)
    });
    let view = cx.update(|window, cx| shell.update(cx, |w, cx| w.view("settings", window, cx)));
    let view = view.unwrap().downcast::<SettingsView>().ok().unwrap();
    (shell, view, cx)
}

fn select(view: &Entity<SettingsView>, cx: &mut VisualTestContext, page: usize) {
    cx.update(|_, cx| view.update(cx, |view, cx| view.select(page, cx)));
    settle(cx);
}

fn open_plugins_page(view: &Entity<SettingsView>, cx: &mut VisualTestContext) {
    for page in 0..12 {
        select(view, cx, page);
        if cx.debug_bounds("plugin-row-late").is_some() {
            return;
        }
    }
    panic!("sem a página Plugins");
}

fn state(cx: &mut VisualTestContext) -> (bool, bool) {
    cx.update(|_, cx| (is_on(cx, "late"), is_new(cx, "late")))
}

fn saved(cx: &mut VisualTestContext) -> BTreeMap<String, bool> {
    cx.update(|_, cx| app::settings(cx).plugins.clone())
}

fn late(on: bool) -> BTreeMap<String, bool> {
    BTreeMap::from([("late".to_owned(), on)])
}

#[gpui_kit::test]
fn what_arrives_off_is_new_until_the_page_is_left(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, view, cx) = open_settings(cx, Settings::default(), dir.path());
    assert_eq!(state(cx), (false, true));
    assert!(cx.update(|_, cx| is_on(cx, "early") && !is_new(cx, "early")));
    assert!(saved(cx).is_empty());

    open_plugins_page(&view, cx);
    assert!(cx.debug_bounds("plugin-new-late").is_some());
    assert!(cx.debug_bounds("plugin-new-early").is_none());
    assert!(cx.debug_bounds("plugins-count-1-2").is_some());
    assert!(saved(cx).is_empty());

    select(&view, cx, 0);
    assert_eq!(saved(cx), late(false));
    assert_eq!(state(cx), (false, false));
    open_plugins_page(&view, cx);
    assert!(cx.debug_bounds("plugin-new-late").is_none());
}

/// Quem ainda não respondeu à primeira abertura continua sem responder.
fn leaving_marks_it_seen(
    cx: &mut TestAppContext,
    leave: impl FnOnce(&Shell, &mut VisualTestContext),
) {
    let dir = vault(&[("a.md", "x\n")]);
    let settings = Settings {
        choose_plugins: true,
        ..Settings::default()
    };
    let (shell, view, cx) = open_settings(cx, settings, dir.path());
    open_plugins_page(&view, cx);
    leave(&shell, cx);
    assert_eq!(saved(cx), late(false));
    assert!(cx.update(|_, cx| app::settings(cx).choose_plugins));
}

#[gpui_kit::test]
fn closing_the_tab_leaves_the_page(cx: &mut TestAppContext) {
    leaving_marks_it_seen(cx, |_, cx| keys(cx, "ctrl-w"));
}

#[gpui_kit::test]
fn another_tab_leaves_the_page(cx: &mut TestAppContext) {
    leaving_marks_it_seen(cx, |shell, cx| open_note(shell, cx, "a.md"));
}

#[gpui_kit::test]
fn turning_it_on_takes_the_label_away(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, view, cx) = open_settings(cx, Settings::default(), dir.path());
    open_plugins_page(&view, cx);
    let switch = cx.debug_bounds("plugin-switch-late").expect("switch");
    cx.simulate_click(switch.center(), Modifiers::none());
    settle(cx);
    assert_eq!(state(cx), (true, false));
    assert_eq!(saved(cx), late(true));
    assert!(cx.debug_bounds("plugin-new-late").is_none());
}

#[gpui_kit::test]
fn the_first_opening_writes_every_plugin(cx: &mut TestAppContext) {
    for full in [false, true] {
        let dir = vault(&[]);
        let (_shell, _view, cx) = open_settings(cx, Settings::default(), dir.path());
        cx.update(|_, cx| {
            let choice = profile(cx, full);
            choose(cx, &choice);
        });
        assert_eq!(saved(cx).len(), 2);
        assert!(!state(cx).1);
    }
}

/// `quiet` não tem cartão: não aparece na página Plugins.
fn init_quiet(cx: &mut App, settings: Settings, dir: Option<PathBuf>) {
    let plugins = [listed_plugin("early"), plugin("quiet", |_| {})];
    app::init(cx, settings, dir, &plugins);
}

#[gpui_kit::test]
fn a_plugin_without_a_card_is_not_asked_about_nor_saved(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let settings = Settings {
        choose_plugins: true,
        ..Settings::default()
    };
    let (_shell, cx) = testing::open(cx, init_quiet, settings, dir.path());
    let asked = cx.update(|_, cx| profile(cx, false));
    assert_eq!(asked.keys().collect::<Vec<_>>(), ["early"]);
    cx.update(|_, cx| choose(cx, &asked));
    assert_eq!(saved(cx), asked);
    assert!(cx.update(|_, cx| is_on(cx, "quiet")));
}
