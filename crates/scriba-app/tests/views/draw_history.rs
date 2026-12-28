//! Desfazer, copiar, colar e imagens no quadro.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{
    ClipboardEntry, ClipboardItem, ExternalPaths, FileDropEvent, Image, ImageFormat, Modifiers,
    TestAppContext, VisualTestContext,
};
use scriba_app::app;
use scriba_app::settings::ThemeChoice;
use scriba_plugin_draw::scene::{Element, Kind, MAX_BYTES, MAX_ELEMENTS, Scene};
use scriba_shell::testing::*;

use crate::draw::{NOTE, PNG, active_text, board, click, drawings, on, open};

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
    let (shell, cx) = open(cx, &dir, on());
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

    // Recortar tira tudo da cena e colar devolve.
    keys(cx, "ctrl-a ctrl-x");
    assert_eq!(saved(&shell, cx).len(), 0);
    keys(cx, "ctrl-v");
    assert_eq!(saved(&shell, cx).len(), before + 2);
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(saved(&shell, cx).len(), before + 2);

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
    let (shell, cx) = open(cx, &dir, on());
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
    let (shell, cx) = open(cx, &dir, on());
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

fn outside(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn copy_files(cx: &mut VisualTestContext, paths: &[PathBuf]) {
    let entry = ClipboardEntry::ExternalPaths(ExternalPaths(paths.iter().cloned().collect()));
    cx.write_to_clipboard(ClipboardItem {
        entries: vec![entry],
    });
}

fn drop_on_board(cx: &mut VisualTestContext, path: PathBuf) {
    let position = cx.debug_bounds("draw-board").expect("quadro").center();
    let paths = ExternalPaths(std::iter::once(path).collect());
    // O ponteiro chega antes: depois de uma tecla, nada está sob ele.
    cx.simulate_mouse_move(position, None, Modifiers::default());
    cx.simulate_event(FileDropEvent::Entered { position, paths });
    settle(cx);
    cx.simulate_event(FileDropEvent::Submit { position });
    settle(cx);
}

fn warnings(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| window.notifications(cx).len())
}

#[gpui_kit::test]
fn a_copied_or_dropped_file_becomes_an_image(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let files = tempfile::tempdir().unwrap();
    let png = outside(files.path(), "foto.png", PNG);
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="20"/>"#;
    let svg = outside(files.path(), "faixa.svg", svg);
    let other = outside(files.path(), "nada.bin", b"nada");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let before = saved(&shell, cx).len();
    click(cx, "draw-board");

    copy_files(cx, std::slice::from_ref(&png));
    keys(cx, "ctrl-v");
    let elements = saved(&shell, cx);
    assert_eq!(elements.len(), before + 1);
    assert_eq!(elements.last().unwrap().kind, Kind::Image);

    drop_on_board(cx, svg);
    let elements = saved(&shell, cx);
    let image = elements.last().unwrap();
    assert_eq!(elements.len(), before + 2);
    assert_eq!(image.width / image.height, 4.);

    assert_eq!(warnings(cx), 0);
    drop_on_board(cx, other);
    assert_eq!(saved(&shell, cx).len(), before + 2);
    assert_eq!(warnings(cx), 1);
}

#[gpui_kit::test]
fn an_image_goes_between_drawings_and_a_heavy_one_is_warned(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let files = tempfile::tempdir().unwrap();
    let mut heavy = PNG.to_vec();
    heavy.resize(3 * 1024 * 1024, 0);
    let heavy = outside(files.path(), "grande.png", &heavy);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "site.excalidraw");
    saved(&shell, cx);
    click(cx, "draw-board");
    copy_files(cx, &[heavy]);
    keys(cx, "ctrl-v");
    saved(&shell, cx);
    assert_eq!(warnings(cx), 1);
    keys(cx, "ctrl-c");

    open_note(&shell, cx, "desenho.excalidraw.md");
    saved(&shell, cx);
    click(cx, "draw-board");
    keys(cx, "ctrl-v");
    let elements = saved(&shell, cx);
    let file = elements.last().unwrap().raw["fileId"].as_str().unwrap();
    let scene = Scene::read(&active_text(&shell, cx)).unwrap();
    let name = scene.embedded[file]
        .trim_start_matches("[[")
        .trim_end_matches("]]");
    assert!(dir.path().join(name).is_file(), "{name}");
}

#[gpui_kit::test]
fn files_the_board_refuses_are_not_read_and_warn_once(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let files = tempfile::tempdir().unwrap();
    let other = outside(files.path(), "video.mp4", b"nada");
    let huge = outside(files.path(), "enorme.png", PNG);
    let file = std::fs::File::options().write(true).open(&huge).unwrap();
    file.set_len(MAX_BYTES as u64 + 1).unwrap();
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let before = saved(&shell, cx).len();
    click(cx, "draw-board");
    copy_files(cx, &[huge, other]);
    keys(cx, "ctrl-v");
    assert_eq!(saved(&shell, cx).len(), before);
    assert_eq!(warnings(cx), 1);
}

#[gpui_kit::test]
fn an_image_redone_after_the_drawing_is_read_again_keeps_its_bytes(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    let set_theme = |cx: &mut VisualTestContext, theme| {
        cx.update(|_, cx| app::update_settings(cx, |settings| settings.appearance.theme = theme));
        settle(cx);
    };
    set_theme(cx, ThemeChoice::Light);
    open_note(&shell, cx, "desenho.excalidraw.md");
    saved(&shell, cx);
    click(cx, "draw-board");
    copy_image(cx);
    keys(cx, "ctrl-v");
    saved(&shell, cx);
    keys(cx, "ctrl-z");
    saved(&shell, cx);
    set_theme(cx, ThemeChoice::Dark);
    keys(cx, "ctrl-y");
    saved(&shell, cx);
    // O refazer não escolhe: o clique no meio, onde a imagem caiu.
    click(cx, "draw-board");
    keys(cx, "ctrl-c");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert!(copied.unwrap().contains("data:image/png"));
}

#[gpui_kit::test]
fn an_erased_image_leaves_the_file_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    let set_theme = |cx: &mut VisualTestContext, theme| {
        cx.update(|_, cx| app::update_settings(cx, |settings| settings.appearance.theme = theme));
        settle(cx);
    };
    set_theme(cx, ThemeChoice::Light);
    open_note(&shell, cx, "desenho.excalidraw.md");
    click(cx, "draw-board");
    let before = saved(&shell, cx).len();
    keys(cx, "ctrl-a");
    keys(cx, "delete");
    assert!(saved(&shell, cx).len() < before);
    let text = active_text(&shell, cx);
    assert!(
        !text.contains("a1b2c3d4e5") && !text.contains("\"isDeleted\": true"),
        "{text}"
    );
    // Lido de novo, o desenho já não cita a imagem.
    set_theme(cx, ThemeChoice::Dark);
    keys(cx, "ctrl-z");
    assert_eq!(saved(&shell, cx).len(), before);
    let text = active_text(&shell, cx);
    assert!(text.contains("a1b2c3d4e5: [[imagem.png]]"), "{text}");
}

#[gpui_kit::test]
fn a_drawing_past_the_limit_warns_once_and_undo_saves_again(cx: &mut TestAppContext) {
    // O que já vem apagado conta e não é desenhado.
    let gone = r#"{"id": "x", "type": "ellipse", "isDeleted": true}"#;
    let all = vec![gone; MAX_ELEMENTS - 1].join(",");
    let full = format!("{{\"type\": \"excalidraw\", \"elements\": [{all}]}}");
    let dir = vault(&[("cheio.excalidraw", &full)]);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "cheio.excalidraw");
    click(cx, "draw-board");
    let paste = |cx: &mut VisualTestContext, text: &str| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
        keys(cx, "ctrl-v");
        saved(&shell, cx).len()
    };
    assert_eq!(paste(cx, "um"), 1);
    assert_eq!(paste(cx, "dois"), 1);
    assert_eq!(paste(cx, "três"), 1);
    assert_eq!(warnings(cx), 1);
    // De volta ao que cabe, o que se muda é escrito.
    keys(cx, "ctrl-z");
    keys(cx, "ctrl-z");
    keys(cx, "ctrl-z");
    assert_eq!(saved(&shell, cx).len(), 0);
}
