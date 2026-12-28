//! Exportar o desenho pelo menu da aba.

use gpui_kit::{ClipboardEntry, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use scriba_app::settings::Settings;
use scriba_plugin_draw::scene::Scene;
use scriba_shell::testing::*;

use crate::draw::{NOTE, click, drawings, open, shows};

/// "Exportar desenho…" é o último item do menu da aba.
fn open_export(cx: &mut VisualTestContext) {
    let tab = cx.debug_bounds("tab-0-0").expect("aba").center();
    cx.simulate_mouse_down(tab, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(tab, MouseButton::Right, Modifiers::default());
    settle(cx);
    keys(cx, "up enter");
    assert!(has_dialog(cx));
}

#[gpui_kit::test]
fn the_tab_menu_saves_and_copies_the_drawing(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let out = tempfile::tempdir().unwrap();
    let (shell, cx) = open(cx, &dir, Settings::default());
    open_note(&shell, cx, "desenho.excalidraw.md");

    open_export(cx);
    assert!(shows(cx, "draw-export-preview"));
    // Cancelar a pergunta do sistema não grava nada.
    click(cx, "draw-export-excalidraw");
    click(cx, "draw-export-save");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    settle(cx);
    assert!(!dir.path().join("desenho.excalidraw").exists());

    // Por cima de um arquivo: nada é gravado antes da resposta à pergunta.
    let dest = out.path().join("saida.excalidraw");
    std::fs::write(&dest, "antes").unwrap();
    open_export(cx);
    click(cx, "draw-export-excalidraw");
    click(cx, "draw-export-save");
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "antes");
    let chosen = dest.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    settle(cx);
    let saved = Scene::read(&std::fs::read_to_string(&dest).unwrap()).unwrap();
    assert_eq!(saved.elements, Scene::read(NOTE).unwrap().elements);

    open_export(cx);
    click(cx, "draw-export-copy");
    assert!(!has_dialog(cx));
    let copied = cx.read_from_clipboard().expect("área de transferência");
    let image = copied.entries().first();
    assert!(matches!(image, Some(ClipboardEntry::Image(_))));
    assert_eq!(content(&dir, "desenho.excalidraw.md"), NOTE);
}
