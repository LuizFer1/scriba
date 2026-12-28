//! A barra de ferramentas do quadro, o que ela cria e o seletor Quadro | Texto.

use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use scriba_plugin_draw::scene::{Element, Kind, Scene};
use scriba_shell::testing::*;

use crate::draw::{NOTE, active_text, board, click, drawings, on, on_screen, open, shows};

/// Os elementos do texto depois da pausa.
fn saved(shell: &Shell, cx: &mut VisualTestContext) -> Vec<Element> {
    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);
    let scene = Scene::read(&active_text(shell, cx)).unwrap();
    let alive = scene.elements.into_iter().filter(|one| !one.is_deleted);
    alive.collect()
}

fn drag(shell: &Shell, cx: &mut VisualTestContext, from: [f64; 2], size: [f32; 2]) {
    let start = on_screen(shell, cx, from);
    let end = start + point(px(size[0]), px(size[1]));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn the_bar_and_the_letters_create_and_erase_elements(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let before = saved(&shell, cx).len();
    let board = board(&shell, cx);
    let layers = board.read_with(cx, |board, _| board.elements());

    click(cx, "draw-tool-rectangle");
    drag(&shell, cx, [500., 80.], [60., 40.]);
    assert_eq!(board.read_with(cx, |board, _| board.selected()), 1);
    let now = board.read_with(cx, |board, _| (board.elements(), board.painted()));
    assert_eq!(now, (layers + 1, layers + 1));
    let elements = saved(&shell, cx);
    assert_eq!(elements.len(), before + 1);
    assert_eq!(elements.last().unwrap().kind, Kind::Rectangle);

    // Linha ponto a ponto: o ponteiro solto leva a ponta.
    keys(cx, "l");
    for at in [[500., 420.], [560., 420.]] {
        let at = on_screen(&shell, cx, at);
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    }
    // O salvamento automático do retângulo não termina a linha.
    wait(cx, 5);
    let far = on_screen(&shell, cx, [600., 420.]);
    cx.simulate_mouse_move(far, None, Modifiers::default());
    cx.simulate_click(far, Modifiers::default());
    settle(cx);
    keys(cx, "enter");
    let elements = saved(&shell, cx);
    let line = elements.last().unwrap();
    assert_eq!(line.kind, Kind::Line);
    assert!((line.width - 100.).abs() < 0.5, "{}", line.width);

    // A borracha sobre a ponta da linha.
    keys(cx, "e");
    let at = on_screen(&shell, cx, [560., 420.]);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(saved(&shell, cx).len(), before + 1);
    assert_eq!(board.read_with(cx, |board, _| board.elements()), layers + 1);
}

#[gpui_kit::test]
fn the_selector_in_the_header_swaps_the_board_and_the_text(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    click(cx, "header-source-text");
    assert!(!shows(cx, "draw-board"));
    assert_eq!(active_text(&shell, cx), NOTE);
    assert!(shows(cx, "header-mode-reading"));
    click(cx, "header-source-own");
    assert!(shows(cx, "draw-board"));
    assert!(!shows(cx, "header-mode-reading"));

    open_note(&shell, cx, "quebrado.excalidraw");
    click(cx, "draw-show-text");
    click(cx, "header-source-own");
    assert!(shows(cx, "draw-error"));

    open_note(&shell, cx, "nota.md");
    assert!(!shows(cx, "header-source-text"));
}

#[gpui_kit::test]
fn the_panel_and_the_shortcuts_style_and_order_elements(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    assert!(!shows(cx, "draw-style"));
    click(cx, "draw-tool-rectangle");
    assert!(shows(cx, "draw-style"));
    click(cx, "draw-width-bold");
    drag(&shell, cx, [500., 80.], [60., 40.]);
    assert_eq!(saved(&shell, cx).last().unwrap().stroke_width, 4.);

    click(cx, "draw.style.stroke-1");
    assert_eq!(saved(&shell, cx).last().unwrap().stroke_color, "#e03131");
    click(cx, "draw.style.background-other");
    keys(cx, "a b c enter");
    assert_eq!(saved(&shell, cx).last().unwrap().background_color, "#abc");
    // O campo abre na cor de agora: só confirmar não a troca, e digitar sim.
    click(cx, "draw.style.background-other");
    assert!(shows(cx, "draw-hex"));
    keys(cx, "enter");
    assert!(!shows(cx, "draw-hex"));
    assert_eq!(saved(&shell, cx).last().unwrap().background_color, "#abc");
    click(cx, "draw.style.background-other");
    keys(cx, "end d e f enter");
    assert_eq!(
        saved(&shell, cx).last().unwrap().background_color,
        "#abcdef"
    );

    let id = saved(&shell, cx).last().unwrap().id.clone();
    keys(cx, "ctrl-shift-[");
    assert_eq!(saved(&shell, cx).first().unwrap().id, id);
    let before = saved(&shell, cx).len();
    keys(cx, "ctrl-d");
    assert_eq!(saved(&shell, cx).len(), before + 1);
    let board = board(&shell, cx);
    let counts = board.read_with(cx, |board, _| (board.elements(), board.painted()));
    assert_eq!(counts.0, counts.1);

    // A opacidade só grava ao soltar.
    let middle = cx.debug_bounds("draw-opacity").expect("opacidade").center();
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(saved(&shell, cx).last().unwrap().opacity, 100.);
    cx.simulate_mouse_up(middle, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(saved(&shell, cx).last().unwrap().opacity, 50.);
}

#[gpui_kit::test]
fn dragging_the_opacity_is_one_undo_step(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    click(cx, "draw-tool-rectangle");
    drag(&shell, cx, [500., 80.], [60., 40.]);
    let opacity =
        |shell: &Shell, cx: &mut VisualTestContext| saved(shell, cx).last().unwrap().opacity;
    let count = saved(&shell, cx).len();

    let bar = cx.debug_bounds("draw-opacity").expect("opacidade");
    let at = |part: f32| point(bar.left() + bar.size.width * part, bar.center().y);
    cx.simulate_mouse_down(at(0.9), MouseButton::Left, Modifiers::default());
    for part in [0.7, 0.5, 0.3] {
        cx.simulate_mouse_move(at(part), MouseButton::Left, Modifiers::default());
        settle(cx);
    }
    cx.simulate_mouse_up(at(0.3), MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(opacity(&shell, cx), 30.);

    click(cx, "draw-undo");
    assert_eq!(opacity(&shell, cx), 100.);
    assert_eq!(saved(&shell, cx).len(), count);
    click(cx, "draw-redo");
    assert_eq!(opacity(&shell, cx), 30.);
}

#[gpui_kit::test]
fn the_status_bar_counts_the_drawing_and_not_its_text(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let total = board(&shell, cx).read_with(cx, |board, _| board.elements());
    let elements = |count: usize| &*format!("status-file-{count} elementos").leak();
    assert!(shows(cx, elements(total)));
    assert!(!shows(cx, "status-file-1 escolhido"));
    assert!(!shows(cx, "status-cursor") && !shows(cx, "status-reading"));

    click(cx, "draw-tool-rectangle");
    drag(&shell, cx, [500., 80.], [60., 40.]);
    assert!(shows(cx, "status-file-1 escolhido"));
    assert!(shows(cx, elements(total + 1)));

    click(cx, "header-source-text");
    assert!(shows(cx, "status-cursor"));
    assert!(!shows(cx, elements(total + 1)));
}

#[gpui_kit::test]
fn the_shortcuts_group_align_and_lock_elements(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let before = saved(&shell, cx).len();
    for at in [[500., 80.], [600., 200.]] {
        click(cx, "draw-tool-rectangle");
        drag(&shell, cx, at, [60., 40.]);
    }
    let both = |shell: &Shell, cx: &mut VisualTestContext| saved(shell, cx).split_off(before);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    // O segundo já está escolhido: Shift junta o primeiro, pela borda.
    let edge = on_screen(&shell, cx, [500., 80.]);
    cx.simulate_click(edge, shift);
    settle(cx);

    keys(cx, "ctrl-shift-left");
    let two = both(&shell, cx);
    assert_eq!(two[0].x, two[1].x);
    keys(cx, "ctrl-g");
    let two = both(&shell, cx);
    assert_eq!(two[0].group_ids.len(), 1);
    assert_eq!(two[0].group_ids, two[1].group_ids);
    keys(cx, "ctrl-shift-l");
    assert!(both(&shell, cx).iter().all(|one| one.locked));
}

#[gpui_kit::test]
fn enter_on_a_focused_button_does_not_open_the_text_of_the_shape(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    click(cx, "draw-tool-rectangle");
    drag(&shell, cx, [500., 80.], [60., 40.]);
    let board = board(&shell, cx);
    let before = board.read_with(cx, |board, _| board.elements());
    keys(cx, "tab enter");
    assert!(cx.update(|window, cx| window.focused_input(cx).is_none()));
    assert_eq!(board.read_with(cx, |board, _| board.elements()), before);
}

#[gpui_kit::test]
fn closing_the_tab_keeps_the_line_still_being_drawn(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    keys(cx, "l");
    for at in [[500., 420.], [560., 420.]] {
        let at = on_screen(&shell, cx, at);
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    }
    keys(cx, "ctrl-w");
    let scene = Scene::read(&content(&dir, "desenho.excalidraw.md")).unwrap();
    let line = scene.elements.last().unwrap();
    assert_eq!(line.kind, Kind::Line);
    assert!((line.width - 60.).abs() < 0.5, "{}", line.width);
}

#[gpui_kit::test]
fn a_change_from_outside_in_the_middle_of_a_drag_leaves_a_copy(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let start = on_screen(&shell, cx, [120., 100.]);
    let end = start + point(px(40.), px(30.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    let outside = NOTE.replace("Linha um", "De fora");
    std::fs::write(dir.path().join("desenho.excalidraw.md"), &outside).unwrap();
    refresh(&shell, cx);
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    wait(cx, 5);
    assert_eq!(content(&dir, "desenho.excalidraw.md"), outside);
    let names = std::fs::read_dir(dir.path()).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let copies: Vec<String> = names
        .filter(|name| name.starts_with("desenho (") && name.ends_with(".excalidraw.md"))
        .collect();
    assert_eq!(copies.len(), 1);
    let scene = Scene::read(&content(&dir, &copies[0])).unwrap();
    let moved = scene.elements.iter().find(|one| one.id == "Rc3fQm9aTz");
    assert!(moved.unwrap().x > 100.25);
}

#[gpui_kit::test]
fn a_gesture_undone_after_it_reached_the_text_leaves_the_text_too(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let start = on_screen(&shell, cx, [120., 100.]);
    let end = start + point(px(40.), px(30.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    keys(cx, "ctrl-s");
    let place = |elements: Vec<Element>| elements[0].x;
    assert!(place(saved(&shell, cx)) > 100.25);
    keys(cx, "escape");
    assert_eq!(place(saved(&shell, cx)), 100.25);
}
