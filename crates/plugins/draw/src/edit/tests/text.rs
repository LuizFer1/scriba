//! O texto: onde o duplo clique escreve, a quebra, o lugar na forma e na seta e
//! o que vai para o arquivo.

use std::collections::BTreeSet;

use super::super::Tool;
use super::super::text::refit;
use super::tools::fields;
use super::*;
use crate::paint::{Font, Theme, layers, raster};
use crate::scene::Kind;

const SITE: &str = include_str!("../../../tests/files/real-site.excalidraw");
const PLAIN: &str = include_str!("../../../tests/files/plain.excalidraw.md");
const STAMP: Stamp = Stamp {
    updated: 1_795_000_000_000,
    nonce: 7,
};

fn stamped(elements: Value) -> Editor {
    let mut editor = editor(elements);
    editor.stamp(STAMP);
    editor
}

fn double_click(editor: &mut Editor, at: Point) {
    click(editor, at, NONE);
    down(editor, at, NONE, 2);
    up(editor);
}

/// Abre o campo em `at`, escreve e fecha.
fn write_at(editor: &mut Editor, at: Point, value: &str) -> Changes {
    double_click(editor, at);
    assert!(editor.typing().is_some(), "{at:?}");
    editor.commit(value)
}

fn written_text(editor: &Editor) -> &Element {
    let mut all = editor.scene().elements.iter();
    all.find(|one| one.kind == Kind::Text && !one.is_deleted)
        .unwrap()
}

fn field<'a>(element: &'a Element, key: &str) -> &'a str {
    element.raw[key].as_str().unwrap()
}

fn middle(element: &Element) -> Point {
    Quad::of(element).center
}

fn shape(kind: &str) -> Value {
    let more = json!({ "type": kind, "backgroundColor": "transparent" });
    json!([rect("a", [0., 0., 200., 100.], more)])
}

#[test]
fn texts_of_the_site_measure_and_wrap_as_the_site_did() {
    let scene = Scene::read(SITE).unwrap();
    let texts = scene.elements.iter().filter(|one| one.kind == Kind::Text);
    let mut bound = 0;
    for text in texts {
        let font = Font::of(text);
        let lines = field(text, "text").split('\n');
        let widest = lines.map(|line| font.width(line)).fold(0., f64::max);
        assert!(
            (widest - text.width).abs() < 2.5,
            "{:?}: {widest} {}",
            field(text, "text"),
            text.width
        );
        let Some(around) = text.container_id() else {
            continue;
        };
        bound += 1;
        let mut elements = scene.elements.clone();
        let at = elements.iter().position(|one| one.id == text.id).unwrap();
        let shape = elements.iter().position(|one| one.id == around).unwrap();
        refit(&mut elements, [at].into_iter());
        let new = &elements[at];
        assert_eq!(field(new, "text"), field(text, "text"));
        assert_eq!(elements[shape].height, scene.elements[shape].height);
        let [a, b] = [middle(new), middle(text)];
        assert!(
            (a[0] - b[0]).hypot(a[1] - b[1]) < 1.5,
            "{:?}: {a:?} {b:?}",
            field(text, "text")
        );
    }
    assert!(bound > 5, "{bound}");
}

#[test]
fn a_double_click_on_nothing_writes_a_new_text_with_the_fields_of_excalidraw() {
    let mut editor = stamped(json!([]));
    let changes = write_at(&mut editor, [50., 40.], "Olá\nmundo");
    assert!(changes.done);
    assert_eq!(changes.elements, [0]);
    let text = written_text(&editor).clone();
    assert_eq!(chosen(&editor), [text.id.as_str()]);
    // O plugin do Obsidian só reconhece ids de 8 letras e números.
    assert_eq!(text.id.len(), 8);
    assert!(text.id.chars().all(|one| one.is_ascii_alphanumeric()));
    assert_eq!((text.x, text.y), (50., 27.5));
    assert_eq!(text.height, 50.);
    let widest = Font::of(&text).width("mundo");
    assert_eq!(text.width, widest);
    let keys: BTreeSet<String> = text.merged().keys().cloned().collect();
    let missing: Vec<_> = fields("text").difference(&keys).cloned().collect();
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(field(&text, "originalText"), "Olá\nmundo");
    assert!(!text.raw.contains_key("rawText"));
}

#[test]
fn the_text_tool_writes_with_one_click_and_returns_to_the_selection() {
    let mut editor = stamped(json!([]));
    editor.choose(Tool::Text);
    down(&mut editor, [10., 10.], NONE, 1);
    // Só abre quando o botão solta.
    assert!(editor.typing().is_none());
    up(&mut editor);
    assert!(editor.typing().is_some());
    editor.commit("um");
    assert_eq!(editor.tool(), Tool::Select);
    assert_eq!(editor.scene().elements.len(), 1);
}

#[test]
fn a_new_text_left_empty_leaves_no_element() {
    let mut editor = stamped(shape("rectangle"));
    let before = editor.scene().clone();
    for at in [[100., 50.], [400., 400.]] {
        assert!(write_at(&mut editor, at, "  \n ").elements.is_empty());
        assert_eq!(editor.scene(), &before, "{at:?}");
    }
}

#[test]
fn a_shape_without_background_takes_the_text_in_its_middle() {
    for kind in ["rectangle", "diamond", "ellipse"] {
        let mut editor = stamped(shape(kind));
        write_at(&mut editor, [100., 50.], "dentro");
        assert_eq!(chosen(&editor), ["a"], "{kind}");
        let text = written_text(&editor);
        assert_eq!(text.container_id(), Some("a"), "{kind}");
        assert_eq!(field(text, "textAlign"), "center");
        assert_eq!(field(text, "verticalAlign"), "middle");
        assert!(near(middle(text), [100., 50.]), "{kind}");
        let around = element(&editor, "a");
        assert_eq!(
            around.bound_elements,
            [json!({ "type": "text", "id": text.id })]
        );
        assert_eq!(around.height, 100., "{kind}");
    }
}

#[test]
fn a_long_text_breaks_at_the_width_and_the_shape_grows_down() {
    let long = "uma frase comprida que não cabe de jeito nenhum numa linha só \
                e pede várias, mais do que a altura da forma dá, com folga";
    for kind in ["rectangle", "diamond", "ellipse"] {
        let mut editor = stamped(shape(kind));
        write_at(&mut editor, [100., 50.], long);
        let around = element(&editor, "a").clone();
        let text = written_text(&editor);
        let wrapped = field(text, "text");
        assert!(wrapped.contains('\n'), "{kind}");
        assert_eq!(wrapped.replace('\n', " "), long, "{kind}");
        assert_eq!(field(text, "originalText"), long);
        assert!(around.height > 100., "{kind}: {}", around.height);
        assert_eq!((around.x, around.y, around.width), (0., 0., 200.), "{kind}");
        assert!(near(middle(text), middle(&around)), "{kind}");
        if kind == "rectangle" {
            // 5 px de margem de cada lado.
            assert!(text.width <= 190.);
            assert_eq!(around.height, text.height + 10.);
        }
    }
}

#[test]
fn a_word_wider_than_the_shape_breaks_in_the_middle() {
    let mut editor = stamped(shape("rectangle"));
    let word = "paralelepípedo".repeat(4);
    write_at(&mut editor, [100., 50.], &word);
    let text = written_text(&editor);
    let wrapped = field(text, "text");
    assert!(wrapped.contains('\n') && wrapped.replace('\n', "") == word);
    assert!(text.width <= 190., "{}", text.width);
}

#[test]
fn resizing_the_shape_breaks_the_text_again() {
    let mut editor = stamped(shape("rectangle"));
    let long = "uma frase que cabe folgada em duas linhas desta forma";
    write_at(&mut editor, [100., 50.], long);
    let lines = |editor: &Editor| field(written_text(editor), "text").lines().count();
    let before = lines(&editor);
    pull(&mut editor, [1., 0.], [-110., 0.], NONE);
    assert!(lines(&editor) > before);
    assert_eq!(field(written_text(&editor), "originalText"), long);
    let around = element(&editor, "a");
    assert!(near(middle(written_text(&editor)), middle(around)));
    pull(&mut editor, [1., 0.], [600., 0.], NONE);
    assert_eq!(lines(&editor), 1);
}

#[test]
fn erasing_the_shape_erases_its_text_and_emptying_the_text_frees_the_shape() {
    let mut editor = stamped(shape("rectangle"));
    write_at(&mut editor, [100., 50.], "dentro");
    let mut emptied = stamped(shape("rectangle"));
    write_at(&mut emptied, [100., 50.], "dentro");

    editor.choose(Tool::Eraser);
    click(&mut editor, [0., 50.], NONE);
    assert!(editor.scene().elements.iter().all(|one| one.is_deleted));

    write_at(&mut emptied, [100., 50.], "");
    assert!(emptied.scene().elements[1].is_deleted);
    assert!(element(&emptied, "a").bound_elements.is_empty());
}

#[test]
fn the_text_of_an_arrow_sits_halfway_and_the_line_stops_around_it() {
    let arrow = json!([{
        "id": "s", "type": "arrow", "x": 0, "y": 0, "width": 300, "height": 0,
        "points": [[0, 0], [300, 0]], "roughness": 0,
    }]);
    let mut editor = stamped(arrow);
    let painted = |editor: &Editor| {
        let (area, svg) = layers(editor.scene(), Theme::Light, &|_| None).remove(0);
        let pixels = raster(&svg, 1., None).unwrap();
        // Os pixels da linha, a um quarto e no meio dela.
        [75., 150.].map(|x| {
            let column = (x - area.x) as u32;
            let row = (-area.y) as u32;
            (row - 2..=row + 2).any(|row| pixels.pixel(column, row).unwrap().alpha() > 0)
        })
    };
    assert_eq!(painted(&editor), [true, true]);
    let changes = write_at(&mut editor, [150., 0.], "sim");
    assert_eq!(changes.elements, [0, 1]);
    assert_eq!(painted(&editor), [true, false]);
    let text = written_text(&editor);
    assert!(near(middle(text), [150., 0.]), "{:?}", bounds(text));
    assert_eq!(element(&editor, "s").height, 0.);
}

#[test]
fn enter_writes_in_the_chosen_shape_and_in_the_chosen_text() {
    let mut editor = stamped(shape("rectangle"));
    click(&mut editor, [0., 50.], NONE);
    editor.pointer(Event::Enter, NONE);
    assert_eq!(editor.typing().unwrap().original, "");
    editor.commit("a");
    editor.pointer(Event::Enter, NONE);
    assert_eq!(editor.typing().unwrap().original, "a");
    editor.commit("a b");
    assert_eq!(editor.scene().elements.len(), 2);
    assert_eq!(field(written_text(&editor), "text"), "a b");
}

#[test]
fn closing_a_text_without_changing_it_keeps_the_same_bytes() {
    let mut editor = Editor::new(Scene::read(PLAIN).unwrap());
    click(&mut editor, [110., 130.], NONE);
    editor.pointer(Event::Enter, NONE);
    let original = editor.typing().unwrap().original.clone();
    assert_eq!(original, "Revisão 🚀");
    assert!(editor.commit(&original).elements.is_empty());
    assert_eq!(editor.scene().write(PLAIN, STAMP).unwrap(), PLAIN);
}

#[test]
fn a_written_note_lists_the_text_as_typed_and_reads_back_the_same() {
    let mut editor = Editor::new(Scene::read(PLAIN).unwrap());
    editor.stamp(STAMP);
    let long = "um texto novo, comprido o bastante para quebrar dentro do retângulo dado";
    click(&mut editor, [110., 130.], NONE);
    editor.pointer(Event::Enter, NONE);
    editor.commit(long);
    write_at(&mut editor, [700., 500.], "solto\n\ncom duas partes");
    let out = editor.scene().write(PLAIN, STAMP).unwrap();
    assert!(out.contains(&format!("{long} ^Tx81kLpQ")), "{out}");
    let new = editor.scene().elements.last().unwrap().id.clone();
    assert!(out.contains(&format!("solto\n\ncom duas partes ^{new}")));
    let mut again = Scene::read(&out).unwrap();
    for (read, kept) in again.elements.iter_mut().zip(&editor.scene().elements) {
        for key in ["text", "originalText"] {
            assert_eq!(read.raw.get(key), kept.raw.get(key), "{}", kept.id);
        }
    }
    assert_eq!(again.elements.len(), editor.scene().elements.len());
}
