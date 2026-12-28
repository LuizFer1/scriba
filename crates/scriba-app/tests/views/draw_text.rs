//! O campo de texto do quadro: teclas, clique fora, acento, colar e o que vai
//! para a nota.

use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{
    ClipboardItem, EntityInputHandler as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    TestAppContext, VisualTestContext,
};
use scriba_app::settings::Settings;
use scriba_plugin_draw::scene::{Element, Kind, Scene};
use scriba_shell::testing::*;

use crate::draw::{NOTE, active_text, board, click, drawings, on_screen, open, shows};

const DRAWING: &str = "desenho.excalidraw.md";
/// Um lugar sem elemento no desenho de exemplo.
const EMPTY: [f64; 2] = [500., 80.];
/// Dentro do retângulo, fora do texto dele.
const RECTANGLE: [f64; 2] = [120., 100.];

fn texts(text: &str) -> Vec<Element> {
    let scene = Scene::read(text).unwrap();
    let alive = scene.elements.into_iter();
    alive
        .filter(|one| one.kind == Kind::Text && !one.is_deleted)
        .collect()
}

fn typed(element: &Element) -> &str {
    element.raw["originalText"].as_str().unwrap()
}

/// O texto novo depois da pausa.
fn saved(shell: &Shell, cx: &mut VisualTestContext) -> Vec<Element> {
    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);
    texts(&active_text(shell, cx))
}

fn click_at(shell: &Shell, cx: &mut VisualTestContext, at: [f64; 2]) {
    let at = on_screen(shell, cx, at);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn double_click_at(shell: &Shell, cx: &mut VisualTestContext, at: [f64; 2]) {
    click_at(shell, cx, at);
    let position = on_screen(shell, cx, at);
    cx.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_event(MouseUpEvent {
        position,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    settle(cx);
}

#[gpui_kit::test]
fn typed_letters_stay_in_the_field_and_escape_writes_them(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, Settings::default());
    open_note(&shell, cx, DRAWING);
    let before = saved(&shell, cx).len();
    let board = board(&shell, cx);
    let layers = board.read_with(cx, |board, _| board.elements());

    keys(cx, "t");
    click_at(&shell, cx, EMPTY);
    assert!(shows(cx, "draw-field"));
    // Letras de ferramentas, espaço, dígitos e o atalho de "Ver tudo".
    let camera = board.read_with(cx, |board, _| board.camera());
    type_text(cx, "Revisão 1 ove!");
    assert!(shows(cx, "draw-field"));
    assert_eq!(board.read_with(cx, |board, _| board.camera()), camera);
    assert_eq!(active_text(&shell, cx), NOTE);
    keys(cx, "escape");
    assert!(!shows(cx, "draw-field"));
    assert_eq!(board.read_with(cx, |board, _| board.selected()), 1);
    let found = saved(&shell, cx);
    assert_eq!(found.len(), before + 1);
    assert_eq!(typed(found.last().unwrap()), "Revisão 1 ove!");
    assert!(active_text(&shell, cx).contains("Revisão 1 ove! ^"));
    assert_eq!(board.read_with(cx, |board, _| board.elements()), layers + 1);
    assert_eq!(board.read_with(cx, |board, _| board.painted()), layers + 1);
}

#[gpui_kit::test]
fn a_dead_key_and_a_pasted_block_end_in_the_text_with_a_click_outside(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, Settings::default());
    open_note(&shell, cx, DRAWING);
    double_click_at(&shell, cx, EMPTY);
    // A tecla morta: o acento fica marcado até a letra chegar.
    cx.update(|window, cx| {
        let field = window.focused_input(cx).expect("campo");
        let field = field.as_textarea().expect("textarea").clone();
        field.update(cx, |field, cx| {
            field.replace_and_mark_text_in_range(None, "´", None, window, cx);
            field.replace_text_in_range(None, "é", window, cx);
        });
    });
    settle(cx);
    cx.write_to_clipboard(ClipboardItem::new_string(" um\r\ndois\ntrês".into()));
    keys(cx, "ctrl-v");
    click_at(&shell, cx, [650., 300.]);
    assert!(!shows(cx, "draw-field"));
    let found = saved(&shell, cx);
    assert_eq!(typed(found.last().unwrap()), "é um\ndois\ntrês");
}

#[gpui_kit::test]
fn enter_writes_inside_the_shape_and_closing_the_tab_keeps_it(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, Settings::default());
    open_note(&shell, cx, DRAWING);
    click_at(&shell, cx, RECTANGLE);
    keys(cx, "enter");
    assert!(shows(cx, "draw-field"));
    // O campo abre com o texto da forma escolhido: escrever o troca.
    type_text(cx, "Outro");
    // Sem Esc: fechar a aba grava o que está no campo.
    keys(cx, "ctrl-w");
    wait(cx, 5);
    let found = texts(&content(&dir, DRAWING));
    let inside = found.iter().find(|one| one.id == "Tx81kLpQ").unwrap();
    assert_eq!(typed(inside), "Outro");
    assert_eq!(inside.container_id(), Some("Rc3fQm9aTz"));
}

#[gpui_kit::test]
fn saving_keeps_the_field_and_the_text_view_takes_what_is_in_it(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, Settings::default());
    open_note(&shell, cx, DRAWING);
    double_click_at(&shell, cx, EMPTY);
    type_text(cx, "metade");
    keys(cx, "ctrl-s");
    wait(cx, 5);
    assert!(shows(cx, "draw-field"));
    assert!(content(&dir, DRAWING).contains("metade ^"));
    type_text(cx, " e fim");

    click(cx, "header-source-text");
    assert!(active_text(&shell, cx).contains("metade e fim ^"));
    click(cx, "header-source-own");
    assert!(!shows(cx, "draw-field"));
    let found = saved(&shell, cx);
    assert_eq!(typed(found.last().unwrap()), "metade e fim");
}
