use gpui_kit::assets::IconName;
use scriba_app::views::base::BaseView;
use scriba_app::views::base::blocks::BaseBlocks;
use scriba_app::views::export::html_to;
use scriba_app::views::query_blocks::QueryBlocks;
use scriba_app::workspace::file_kinds::file_kinds;

use super::bars::{choose, right_click};
use super::*;

/// Os botões do trilho com tudo ligado, de cima para baixo.
const RAIL: [&str; 9] = [
    "rail-files",
    "rail-search",
    "rail-tags",
    "rail-tasks",
    "rail-calendar",
    "rail-graph",
    "rail-report",
    "rail-pomodoro",
    "rail-settings",
];

fn with_plugin_off(id: &str) -> Settings {
    Settings {
        plugins: [(id.to_owned(), false)].into(),
        ..Settings::default()
    }
}

/// Os botões que aparecem, de cima para baixo.
fn rail(cx: &mut VisualTestContext) -> Vec<&'static str> {
    let mut shown: Vec<(f32, &str)> = RAIL
        .into_iter()
        .filter_map(|name| Some((f32::from(cx.debug_bounds(name)?.origin.y), name)))
        .collect();
    shown.sort_by(|a, b| a.0.total_cmp(&b.0));
    shown.into_iter().map(|(_, name)| name).collect()
}

#[gpui_kit::test]
fn a_view_of_a_plugin_that_is_off_at_start_is_not_there(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_plugin_off("search"), dir.path());
    let without: Vec<&str> = RAIL.into_iter().filter(|b| *b != "rail-search").collect();
    assert_eq!(rail(cx), without);
}

#[gpui_kit::test]
fn an_unknown_plugin_in_the_settings_changes_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_plugin_off("nada"), dir.path());
    assert_eq!(rail(cx), RAIL);
}

#[gpui_kit::test]
fn a_plugin_that_is_off_at_start_brings_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_plugin_off("search"), dir.path());
    assert!(cx.debug_bounds("rail-search").is_none());
    let ids: Vec<&str> = cx.update(|_, cx| {
        let registry = &cx.global::<Commands>().registry;
        assert!(registry.get("view.search").is_none());
        registry.iter().map(|command| command.id).collect()
    });
    let without: Vec<&str> = commands::ORDER
        .into_iter()
        .filter(|id| *id != "view.search")
        .collect();
    assert_eq!(ids, without);
}

#[gpui_kit::test]
fn the_shortcut_of_a_plugin_that_is_off_is_free_and_remembered(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let mut settings = with_plugin_off("search");
    settings
        .keybindings
        .insert("view.search".to_owned(), "ctrl-w".to_owned());
    let (shell, cx) = open(cx, settings, dir.path());
    cx.update(|_, cx| {
        let keymap = &cx.global::<Commands>().keymap;
        assert_eq!(keymap.keys_for("tab.close"), Some("ctrl-w"));
        assert_eq!(keymap.rejected, []);
        let kept = app::settings(cx).keybindings.get("view.search");
        assert_eq!(kept.map(String::as_str), Some("ctrl-w"));
    });
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-w");
    assert_eq!(tabs(&shell, cx), Vec::<String>::new());
}

#[gpui_kit::test]
fn a_base_file_opens_as_text_without_its_plugin(cx: &mut TestAppContext) {
    const BASE: &str = "views:\n  - type: table\n";
    let dir = vault(&[("x.base", BASE)]);
    let (shell, cx) = open(cx, with_plugin_off("bases"), dir.path());
    let tree = shell.read_with(cx, |shell, cx| shell.vault().read(cx).notes());
    assert_eq!(tree, [vault_path("x.base")]);
    let icon = cx.update(|_, cx| file_kinds(cx).icon(&vault_path("x.base")));
    assert!(icon == IconName::File);

    open_note(&shell, cx, "x.base");
    shell.read_with(cx, |shell, cx| {
        assert_eq!(shell.mode(cx), NoteMode::Source);
        assert!(shell.active_custom::<BaseView>().is_none());
        assert!(shell.active_editor(cx).is_some());
    });
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_active_tab(window, cx)
    });
    assert_eq!(content(&dir, "x.base"), BASE);
}

#[gpui_kit::test]
fn blocks_of_a_plugin_that_is_off_are_code(cx: &mut TestAppContext) {
    let note = "```query\ntag:#x\n```\n\n```base\nviews: []\n```\n";
    let dir = vault(&[("nota.md", note), ("a.md", "um #x\n")]);
    let mut settings = with_plugin_off("search");
    settings.plugins.insert("bases".to_owned(), false);
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "nota.md");
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("nota.html");
    let path = vault_path("nota.md");
    let result = shell.read_with(cx, |shell, cx| {
        assert!(shell.block_host::<QueryBlocks>().is_none());
        assert!(shell.block_host::<BaseBlocks>().is_none());
        html_to(shell, &path, &dest, cx)
    });
    assert!(result.is_ok());
    let html = std::fs::read_to_string(&dest).unwrap();
    assert!(
        html.contains("<pre><code class=\"language-query\">tag:#x"),
        "{html}"
    );
    assert!(
        html.contains("<pre><code class=\"language-base\">views: []"),
        "{html}"
    );
}

#[gpui_kit::test]
fn the_right_panel_shows_what_is_left(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let mut settings = with_plugin_off("outline");
    for id in ["backlinks", "outgoing"] {
        settings.plugins.insert(id.to_owned(), false);
    }
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "a.md");
    on_shell(&shell, cx, |shell, _, cx| {
        if shell.right_open() {
            shell.toggle_right_sidebar(cx);
        }
        shell.toggle_right_sidebar(cx);
    });
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).open_right_view()),
        Some("pomodoro")
    );
    assert!(cx.debug_bounds("right-pomodoro").is_some());
    assert!(cx.debug_bounds("right-outline").is_none());
}

#[gpui_kit::test]
fn hiding_an_icon_keeps_the_place_of_a_plugin_that_is_off(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_plugin_off("search"), dir.path());
    right_click(cx, "rail-tasks");
    // No menu: arquivos, tags, tarefas.
    choose(cx, 2);
    assert!(cx.debug_bounds("rail-tasks").is_none());
    let saved = cx.update(|_, cx| app::settings(cx).ribbon.clone().expect("ribbon"));
    assert_eq!(saved[..3], ["files", "search", "tags"]);
    assert!(!saved.contains(&"tasks".to_owned()), "{saved:?}");
}

#[gpui_kit::test]
fn hiding_a_status_item_does_not_bring_reading_time(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um dois\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    right_click(cx, "status-words-2");
    // No menu: salvo, workspace, indicadores, posição, palavras.
    choose(cx, 4);
    assert!(cx.debug_bounds("status-words-2").is_none());
    assert!(cx.debug_bounds("status-reading").is_none());
}
