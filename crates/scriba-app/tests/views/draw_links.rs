//! O link de um elemento: ligar, abrir pelo ícone, backlinks e renomear.

use gpui_kit::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use scriba_plugin_draw::scene::{Element, Scene};
use scriba_shell::testing::*;

use crate::draw::{active_text, board, click, on, on_screen, open, shows};

const DRAWING: &str = r##"---
excalidraw-plugin: parsed
---
# Excalidraw Data

## Text Elements
ver [[Plano]] ^texto001

%%
## Drawing
```json
{"type": "excalidraw", "version": 2, "elements": [
{"id": "caixa001", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 60,
 "backgroundColor": "#a5d8ff"},
{"id": "texto001", "type": "text", "x": 0, "y": 200, "width": 120, "height": 25,
 "text": "ver [[Plano]]", "originalText": "ver [[Plano]]", "fontSize": 20, "fontFamily": 5}
], "appState": {}, "files": {}}
```
%%
"##;

fn element(shell: &Shell, cx: &mut VisualTestContext, id: &str) -> Element {
    wait(cx, 1);
    let scene = Scene::read(&active_text(shell, cx)).unwrap();
    let found = scene.elements.into_iter().find(|one| one.id == id);
    found.expect("elemento")
}

/// Escolhe o retângulo e liga ao que for digitado.
fn link_box(shell: &Shell, cx: &mut VisualTestContext, typed: &str) {
    let at = on_screen(shell, cx, [50., 30.]);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    keys(cx, "ctrl-k");
    assert!(has_dialog(cx));
    cx.simulate_input(typed);
    settle(cx);
    keys(cx, "enter");
}

fn backlinks(shell: &Shell, cx: &mut VisualTestContext, path: &str) -> Vec<String> {
    let path = vault_path(path);
    shell.read_with(cx, |shell, cx| {
        let data = shell.index().read(cx).data();
        let found = data.links.backlinks(&path);
        found.iter().map(|one| one.source.to_string()).collect()
    })
}

#[gpui_kit::test]
fn a_linked_element_counts_in_backlinks_opens_and_follows_renames(cx: &mut TestAppContext) {
    let dir = vault(&[("d.excalidraw.md", DRAWING), ("Plano.md", "x\n")]);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "d.excalidraw.md");
    // Só o texto, que cita a nota, tem ícone.
    assert!(shows(cx, "draw-link-0") && !shows(cx, "draw-link-1"));

    link_box(&shell, cx, "Plano");
    assert_eq!(
        element(&shell, cx, "caixa001").link.as_deref(),
        Some("[[Plano]]")
    );
    let text = active_text(&shell, cx);
    assert!(text.contains("## Element Links\ncaixa001: [[Plano]]"));
    let json = text.split("```json").nth(1).unwrap_or_default();
    assert!(
        json.replace(' ', "").contains("\"link\":\"[[Plano]]\""),
        "{text}"
    );
    assert!(shows(cx, "draw-link-1"));
    assert!(backlinks(&shell, cx, "Plano.md").contains(&"d.excalidraw.md".to_owned()));

    rename(&shell, cx, "Plano.md", "Meta", false);
    assert_eq!(
        element(&shell, cx, "caixa001").link.as_deref(),
        Some("[[Meta]]")
    );
    assert_eq!(board(&shell, cx).read_with(cx, |b, _| b.elements()), 2);

    for icon in ["draw-link-0", "draw-link-1"] {
        open_note(&shell, cx, "d.excalidraw.md");
        click(cx, icon);
        let open = shell.read_with(cx, |shell, _| shell.active_path());
        assert_eq!(open, Some(vault_path("Meta.md")), "{icon}");
    }
}

#[gpui_kit::test]
fn an_address_opens_in_the_browser_and_a_script_does_not(cx: &mut TestAppContext) {
    let script = DRAWING.replace(
        "\"backgroundColor\"",
        "\"link\": \"javascript:alert(1)\", \"backgroundColor\"",
    );
    let dir = vault(&[("d.excalidraw.md", DRAWING), ("s.excalidraw.md", &script)]);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "s.excalidraw.md");
    click(cx, "draw-link-0");
    assert_eq!(cx.opened_url(), None);

    open_note(&shell, cx, "d.excalidraw.md");
    link_box(&shell, cx, "https://x.org/a");
    click(cx, "draw-link-0");
    assert_eq!(cx.opened_url().as_deref(), Some("https://x.org/a"));

    // Sem nada digitado, a primeira linha tira o link.
    link_box(&shell, cx, "");
    assert_eq!(element(&shell, cx, "caixa001").link, None);
}

#[gpui_kit::test]
fn a_plain_excalidraw_file_opens_its_link_too(cx: &mut TestAppContext) {
    let site = r#"{"type": "excalidraw", "version": 2, "elements": [
        {"id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 90, "height": 60,
         "link": "[[Plano]]"}]}"#;
    let dir = vault(&[("d.excalidraw", site), ("Plano.md", "x\n")]);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "d.excalidraw");
    click(cx, "draw-link-0");
    let open = shell.read_with(cx, |shell, _| shell.active_path());
    assert_eq!(open, Some(vault_path("Plano.md")));
}

#[gpui_kit::test]
fn the_corner_grip_of_a_linked_element_still_resizes(cx: &mut TestAppContext) {
    let linked = DRAWING.replace(
        "\"backgroundColor\"",
        "\"link\": \"[[Plano]]\", \"backgroundColor\"",
    );
    let dir = vault(&[("d.excalidraw.md", &linked), ("Plano.md", "x\n")]);
    let mut settings = on();
    settings.appearance.zoom = 1.5;
    let (shell, cx) = open(cx, &dir, settings);
    open_note(&shell, cx, "d.excalidraw.md");
    let middle = on_screen(&shell, cx, [50., 30.]);
    cx.simulate_click(middle, Modifiers::default());
    settle(cx);
    // A alça fica 8 px de tela para fora do canto, nos dois eixos.
    let grip = on_screen(&shell, cx, [100., 0.]) + point(px(8.), px(-8.));
    let end = grip + point(px(40.), px(-20.));
    cx.simulate_mouse_down(grip, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert!(!shows(cx, "draw-link-0"), "sem ícones durante o gesto");
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    settle(cx);
    let open = shell.read_with(cx, |shell, _| shell.active_path());
    assert_eq!(open, Some(vault_path("d.excalidraw.md")));
    assert!(element(&shell, cx, "caixa001").width > 100.);
}

#[gpui_kit::test]
fn a_gesture_just_made_is_written_when_a_link_leaves_the_drawing(cx: &mut TestAppContext) {
    let dir = vault(&[("d.excalidraw.md", DRAWING), ("Plano.md", "x\n")]);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "d.excalidraw.md");
    let at = on_screen(&shell, cx, [50., 30.]);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    keys(cx, "right");
    // Sem a pausa que leva o gesto ao texto.
    click(cx, "draw-link-0");
    let open = shell.read_with(cx, |shell, _| shell.active_path());
    assert_eq!(open, Some(vault_path("Plano.md")));
    wait(cx, 5);
    let scene = Scene::read(&content(&dir, "d.excalidraw.md")).unwrap();
    assert_eq!(scene.elements[0].x, 1.);
}

#[gpui_kit::test]
fn a_link_to_a_drawing_that_does_not_exist_creates_a_drawing(cx: &mut TestAppContext) {
    let linked = DRAWING.replace(
        "\"backgroundColor\"",
        "\"link\": \"[[Novo.excalidraw]]\", \"backgroundColor\"",
    );
    let dir = vault(&[("d.excalidraw.md", &linked)]);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "d.excalidraw.md");
    click(cx, "draw-link-0");
    assert!(has_dialog(cx));
    keys(cx, "enter");
    let open = shell.read_with(cx, |shell, _| shell.active_path());
    assert_eq!(open, Some(vault_path("Novo.excalidraw.md")));
    assert!(shows(cx, "draw-board") && !shows(cx, "draw-error"));
    assert!(Scene::read(&content(&dir, "Novo.excalidraw.md")).is_ok());
}
