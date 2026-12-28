//! Desfazer, copiar, colar e imagens no quadro.

use std::time::Duration;

use gpui_kit::{ClipboardItem, Image, ImageFormat, TestAppContext, VisualTestContext};
use scriba_app::settings::Settings;
use scriba_plugin_draw::scene::{Element, Kind, Scene};
use scriba_shell::testing::*;

use crate::draw::{NOTE, PNG, active_text, board, click, drawings, open};

fn saved(shell: &Shell, cx: &mut VisualTestContext) -> Vec<Element> {
    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);
    let scene = Scene::read(&active_text(shell, cx)).unwrap();
    let alive = scene.elements.into_iter().filter(|one| !one.is_deleted);
    alive.collect()
}

fn copy_image(cx: &mut VisualTestContext) {
    let image = Image::from_bytes(ImageFormat::Png, PNG.to_vec());
    cx.write_to_clipboard(ClipboardItem::new_image(&image));
}

#[gpui_kit::test]
fn copy_paste_and_undo_reach_the_note(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, Settings::default());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let before = saved(&shell, cx).len();
    let board = board(&shell, cx);
    let layers = board.read_with(cx, |board, _| board.elements());
    click(cx, "draw-board");

    cx.write_to_clipboard(ClipboardItem::new_string("colado".into()));
    keys(cx, "ctrl-v");
    assert_eq!(saved(&shell, cx).len(), before + 1);
    keys(cx, "ctrl-c ctrl-v");
    let elements = saved(&shell, cx);
    assert_eq!(elements.len(), before + 2);
    assert_eq!(elements.last().unwrap().source_text(), Some("colado"));

    // O salvamento automático não esvazia a lista.
    wait(cx, 5);
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(saved(&shell, cx).len(), before);
    let now = board.read_with(cx, |board, _| (board.elements(), board.painted()));
    assert_eq!(now, (layers, layers));
    keys(cx, "ctrl-y");
    assert_eq!(saved(&shell, cx).len(), before + 1);
    let now = board.read_with(cx, |board, _| (board.elements(), board.painted()));
    assert_eq!(now, (layers + 1, layers + 1));
}

#[gpui_kit::test]
fn a_pasted_image_goes_to_the_attachments_or_into_the_file(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, Settings::default());
    for (path, is_note) in [("desenho.excalidraw.md", true), ("site.excalidraw", false)] {
        open_note(&shell, cx, path);
        saved(&shell, cx);
        click(cx, "draw-board");
        copy_image(cx);
        keys(cx, "ctrl-v");
        let elements = saved(&shell, cx);
        let image = elements.last().unwrap();
        assert_eq!(image.kind, Kind::Image);
        let file = image.raw["fileId"].as_str().unwrap();
        let scene = Scene::read(&active_text(&shell, cx)).unwrap();
        if is_note {
            let target = &scene.embedded[file];
            let name = target.trim_start_matches("[[").trim_end_matches("]]");
            assert!(dir.path().join(name).is_file(), "{target}");
        } else {
            let url = scene.files[file]["dataURL"].as_str().unwrap();
            assert!(url.starts_with("data:image/png;base64,"));
        }
        let board = board(&shell, cx);
        let counts = board.read_with(cx, |board, _| (board.elements(), board.painted()));
        assert_eq!(counts.0, counts.1);
    }
}

#[gpui_kit::test]
fn a_change_from_outside_empties_the_undo_list(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, Settings::default());
    open_note(&shell, cx, "desenho.excalidraw.md");
    click(cx, "draw-board");
    cx.write_to_clipboard(ClipboardItem::new_string("colado".into()));
    keys(cx, "ctrl-v");
    saved(&shell, cx);
    // Passa o salvamento automático.
    wait(cx, 5);
    assert_ne!(
        std::fs::read_to_string(dir.path().join("desenho.excalidraw.md")).unwrap(),
        NOTE
    );
    // A nota volta a ser a de antes, como se outro programa a gravasse.
    std::fs::write(dir.path().join("desenho.excalidraw.md"), NOTE).unwrap();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.refresh_from_disk(window, cx));
    });
    settle(cx);
    assert_eq!(active_text(&shell, cx), NOTE);
    keys(cx, "ctrl-z");
    saved(&shell, cx);
    assert_eq!(active_text(&shell, cx), NOTE);
    // A tecla chega ao quadro: o que se faz depois desfaz.
    keys(cx, "ctrl-v");
    assert_ne!(
        saved(&shell, cx).len(),
        Scene::read(NOTE).unwrap().elements.len()
    );
    keys(cx, "ctrl-z");
    assert_eq!(
        saved(&shell, cx).len(),
        Scene::read(NOTE).unwrap().elements.len()
    );
}
