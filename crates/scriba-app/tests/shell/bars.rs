use super::*;

fn with_rail(ids: &[&str]) -> Settings {
    Settings {
        ribbon: Some(ids.iter().map(|id| (*id).to_owned()).collect()),
        ..Settings::default()
    }
}

#[gpui_kit::test]
fn the_ribbon_shows_only_the_configured_views(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_rail(&["files", "tasks", "calendar"]), dir.path());
    let all: Vec<String> = cx.update(|_, cx| {
        cx.global::<ViewRegistry>()
            .placed(Placement::Left)
            .chain(cx.global::<ViewRegistry>().placed(Placement::Main))
            .chain(cx.global::<ViewRegistry>().placed(Placement::Right))
            .map(|spec| spec.id.to_owned())
            .collect()
    });
    for id in all {
        let shown = cx
            .debug_bounds(Box::leak(format!("rail-{id}").into_boxed_str()))
            .is_some();
        let expected = ["files", "tasks", "calendar"].contains(&id.as_str());
        assert_eq!(shown, expected, "rail-{id}");
    }
}

#[gpui_kit::test]
fn the_status_bar_shows_only_the_configured_items(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um dois\n")]);
    let settings = Settings {
        status_bar: Some(vec!["words".to_owned()]),
        ..Settings::default()
    };
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "a.md");
    assert!(cx.debug_bounds("status-words-2").is_some());
    assert!(cx.debug_bounds("status-reading").is_none());
    for hidden in ["status-saved", "status-cursor"] {
        assert!(cx.debug_bounds(hidden).is_none(), "{hidden}");
    }
}

#[gpui_kit::test]
fn the_default_status_bar_keeps_saved_left_of_the_words(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um dois\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let saved = cx.debug_bounds("status-saved").expect("saved");
    let words = cx.debug_bounds("status-words-2").expect("words");
    assert!(saved.origin.x < words.origin.x);
}

#[gpui_kit::test]
fn hiding_a_view_keeps_its_command(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_rail(&["files"]), dir.path());
    assert!(cx.debug_bounds("rail-tasks").is_none());
    assert!(cx.update(|_, cx| cx.global::<Commands>().registry.get("tasks.open").is_some()));
    assert!(cx.debug_bounds("tab-0-0").is_none());
    run_from_palette(cx, "tasks.cmd.open");
    assert!(cx.debug_bounds("tab-0-0").is_some());
    assert!(cx.debug_bounds("rail-tasks").is_none());
    assert!(cx.update(|_, cx| cx.global::<Commands>().registry.get("tasks.open").is_some()));
}
