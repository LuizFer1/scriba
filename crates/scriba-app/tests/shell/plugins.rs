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
