use super::*;
use gpui_kit::MouseButton;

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

fn right_click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_mouse_down(bounds.center(), MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(bounds.center(), MouseButton::Right, Modifiers::default());
    settle(cx);
}

/// Escolhe o item `n` (0 = primeiro) do menu aberto, pelo teclado.
fn choose(cx: &mut VisualTestContext, n: usize) {
    for _ in 0..=n {
        keys(cx, "down");
    }
    keys(cx, "enter");
}

#[gpui_kit::test]
fn hiding_an_icon_from_the_rail_menu_survives_a_restart(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    let index = cx.update(|_, cx| {
        let views = cx.global::<ViewRegistry>();
        let right = views.placed(Placement::Right).filter(|spec| spec.rail);
        let ids: Vec<&str> = views
            .placed(Placement::Left)
            .chain(views.placed(Placement::Main))
            .chain(right)
            .map(|spec| spec.id)
            .collect();
        ids.iter().position(|id| *id == "tasks").expect("tasks")
    });
    assert!(cx.debug_bounds("rail-tasks").is_some());
    right_click(cx, "rail-tasks");
    choose(cx, index);
    assert!(cx.debug_bounds("rail-tasks").is_none());
    let saved = cx.update(|_, cx| app::settings(cx).clone());
    assert!(
        saved
            .ribbon
            .is_some_and(|list| !list.iter().any(|id| id == "tasks"))
    );
    cx.update(|_, cx| app::init(cx, app::settings(cx).clone(), None));
    assert!(cx.update(|_, cx| {
        app::settings(cx)
            .ribbon
            .as_ref()
            .is_some_and(|l| !l.contains(&"tasks".to_owned()))
    }));
}

#[gpui_kit::test]
fn moving_a_status_item_up_changes_the_order(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um dois\n")]);
    let (shell, cx) = open(cx, with_reading_time(), dir.path());
    open_note(&shell, cx, "a.md");
    let x = |cx: &mut VisualTestContext, id| cx.debug_bounds(id).expect(id).origin.x;
    assert!(x(cx, "status-words-2") < x(cx, "status-reading"));
    right_click(cx, "status-reading");
    // Sete itens marcáveis; depois "Mover para cima".
    choose(cx, 7);
    assert!(x(cx, "status-reading") < x(cx, "status-words-2"));
}
