use super::*;
use gpui_kit::MouseButton;

fn four() -> TempDir {
    vault(&[("a.md", "a"), ("b.md", "b"), ("c.md", "c"), ("d.md", "d")])
}

fn open_all<'a>(cx: &'a mut TestAppContext, dir: &TempDir) -> (Shell, &'a mut VisualTestContext) {
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    for name in ["a.md", "b.md", "c.md", "d.md"] {
        open_note(&shell, cx, name);
    }
    (shell, cx)
}

fn run(shell: &Shell, cx: &mut VisualTestContext, id: &str) {
    on_shell(shell, cx, |w, window, cx| {
        scriba_shell::commands::shell::run(w, id, window, cx)
    });
}

#[gpui_kit::test]
fn pinning_moves_the_tab_to_the_left(cx: &mut TestAppContext) {
    let dir = four();
    let (shell, cx) = open_all(cx, &dir);
    run(&shell, cx, "tab.pin");
    assert_eq!(tabs(&shell, cx), ["d.md", "a.md", "b.md", "c.md"]);
}

#[gpui_kit::test]
fn close_others_keeps_the_pinned_and_the_current(cx: &mut TestAppContext) {
    let dir = four();
    let (shell, cx) = open_all(cx, &dir);
    open_note(&shell, cx, "a.md");
    run(&shell, cx, "tab.pin");
    open_note(&shell, cx, "c.md");
    run(&shell, cx, "tab.close_others");
    assert_eq!(tabs(&shell, cx), ["a.md", "c.md"]);
}

#[gpui_kit::test]
fn close_right_spares_the_pinned(cx: &mut TestAppContext) {
    let dir = four();
    let (shell, cx) = open_all(cx, &dir);
    open_note(&shell, cx, "d.md");
    run(&shell, cx, "tab.pin");
    open_note(&shell, cx, "b.md");
    run(&shell, cx, "tab.close_right");
    assert_eq!(tabs(&shell, cx), ["d.md", "a.md", "b.md"]);
}

#[gpui_kit::test]
fn ctrl_w_does_not_close_a_pinned_tab(cx: &mut TestAppContext) {
    let dir = four();
    let (shell, cx) = open_all(cx, &dir);
    run(&shell, cx, "tab.pin");
    keys(cx, "ctrl-w");
    assert_eq!(tabs(&shell, cx).len(), 4);
}

#[gpui_kit::test]
fn a_link_in_a_pinned_tab_opens_another_tab(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("inicio.md", "# Início\n\nveja [[destino]]\n"),
        ("destino.md", "# D\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "inicio.md");
    run(&shell, cx, "tab.pin");
    click_text(&shell, cx, "destino", Modifiers::default());
    assert_eq!(tabs(&shell, cx), ["inicio.md", "destino.md"]);
    assert_eq!(active(&shell, cx).as_deref(), Some("destino.md"));
}

#[gpui_kit::test]
fn a_pinned_tab_comes_back_pinned_after_reopening(cx: &mut TestAppContext) {
    let dir = four();
    let (shell, cx) = open_all(cx, &dir);
    run(&shell, cx, "tab.pin");
    on_shell(&shell, cx, |w, window, cx| w.close_vault(window, cx));
    on_shell(&shell, cx, |w, window, cx| {
        w.open_external(dir.path(), window, cx)
    });
    assert_eq!(tabs(&shell, cx), ["d.md", "a.md", "b.md", "c.md"]);
    open_note(&shell, cx, "c.md");
    run(&shell, cx, "tab.close_others");
    assert_eq!(tabs(&shell, cx), ["d.md", "c.md"]);
}

fn right_click_tab(cx: &mut VisualTestContext, index: usize) {
    let bounds = cx
        .debug_bounds(["tab-0-0", "tab-0-1", "tab-0-2", "tab-0-3"][index])
        .expect("aba");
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
fn right_click_opens_the_tab_menu_and_pin_pins(cx: &mut TestAppContext) {
    let dir = four();
    let (shell, cx) = open_all(cx, &dir);
    right_click_tab(cx, 1);
    choose(cx, 0);
    assert_eq!(tabs(&shell, cx), ["b.md", "a.md", "c.md", "d.md"]);
}

#[gpui_kit::test]
fn the_menu_close_others_keeps_the_pinned_and_the_clicked(cx: &mut TestAppContext) {
    let dir = four();
    let (shell, cx) = open_all(cx, &dir);
    open_note(&shell, cx, "a.md");
    run(&shell, cx, "tab.pin");
    right_click_tab(cx, 3);
    choose(cx, 2);
    assert_eq!(tabs(&shell, cx), ["a.md", "d.md"]);
}
