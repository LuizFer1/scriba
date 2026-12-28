//! O texto: onde o duplo clique escreve, a quebra, o lugar na forma e na seta e
//! o que vai para o arquivo.

use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_4;
use std::time::Instant;

use super::super::Tool;
use super::super::text::refit;
use super::tools::fields;
use super::*;
use crate::paint::{Font, MEASURED, Theme, layers, raster, rotate};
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
        refit(&mut elements, [at].into_iter(), |_| -1.);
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
        let (area, svg) = layers(editor.scene(), Theme::Light, &|_| None)
            .next()
            .unwrap();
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

/// Um retângulo com um texto de 20 px no meio, com os campos de `more` nele.
fn labelled(more: Value) -> Value {
    let bound = json!({
        "backgroundColor": "transparent",
        "boundElements": [{ "type": "text", "id": "t" }],
    });
    let mut text = json!({
        "id": "t", "type": "text", "containerId": "a", "x": 80, "y": 38, "width": 40,
        "height": 25, "fontSize": 20, "textAlign": "center", "verticalAlign": "middle",
        "text": "oi", "originalText": "oi",
    });
    for (key, value) in more.as_object().into_iter().flatten() {
        text[key] = value.clone();
    }
    json!([rect("a", [0., 0., 200., 100.], bound), text])
}

#[test]
fn resizing_from_the_top_keeps_the_other_side_while_the_text_grows_the_shape() {
    let long = "uma frase comprida que pede várias linhas quando a forma fica bem estreita";
    let cases = [[-1., -1.], [0., -1.], [1., -1.]];
    for angle in [0., FRAC_PI_4] {
        for side in cases {
            for modifiers in [NONE, ALT] {
                let turned = json!({ "angle": angle, "backgroundColor": "transparent" });
                let mut editor = stamped(json!([rect("a", [0., 0., 200., 100.], turned)]));
                write_at(&mut editor, [100., 50.], long);
                let before = Quad::of(element(&editor, "a"));
                let [w, h] = before.half;
                // O lado oposto à alça, ou o meio com Alt.
                let kept = if modifiers.alt {
                    [0., 0.]
                } else {
                    [-side[0] * w, h]
                };
                let fixed = before.place(kept);
                let by = rotate([-side[0] * 90., 60.], [0., 0.], angle);
                pull(&mut editor, side, by, modifiers);
                let after = Quad::of(element(&editor, "a"));
                let [w, h] = after.half;
                let kept = if modifiers.alt {
                    [0., 0.]
                } else {
                    [-side[0] * w, h]
                };
                let found = after.place(kept);
                let case = format!("{angle} {side:?} {modifiers:?}");
                assert!(near(found, fixed), "{case}: {found:?} {fixed:?}");
                // O texto não deixou a forma ficar do tamanho pedido.
                assert!(h > before.half[1] - 30., "{case}");
            }
        }
    }
}

#[test]
fn a_shape_pulled_through_its_top_grows_away_from_it() {
    let mut editor = stamped(shape("rectangle"));
    write_at(&mut editor, [100., 50.], "dentro");
    pull(&mut editor, [0., 1.], [0., -110.], NONE);
    let around = element(&editor, "a");
    assert_eq!((around.y + around.height, around.height), (0., 35.));
}

#[test]
fn resizing_keeps_what_was_written_and_editing_replaces_it() {
    let written = "[[Nota|um apelido comprido]] e mais umas palavras";
    let shown = "um apelido comprido e mais umas palavras";
    let more = json!({ "rawText": written, "originalText": shown, "text": shown });
    let mut editor = stamped(labelled(more));
    click(&mut editor, [0., 50.], NONE);
    pull(&mut editor, [1., 0.], [-60., 0.], NONE);
    let text = written_text(&editor);
    assert_eq!(field(text, "rawText"), written);
    assert_eq!(field(text, "originalText"), shown);
    assert!(field(text, "text").contains('\n'));
    assert_eq!(field(text, "text").replace('\n', " "), shown);

    // Na nota, a lista guarda o `rawText`: só uma edição a troca.
    let line = "[[Nota|Revisão 🚀]]";
    let note = PLAIN.replace("Revisão 🚀 ^", &format!("{line} ^")).replace(
        "\"originalText\": \"Revisão 🚀\",",
        &format!("\"originalText\": \"Revisão 🚀\",\n\"rawText\": \"{line}\","),
    );
    let mut editor = Editor::new(Scene::read(&note).unwrap());
    editor.stamp(STAMP);
    click(&mut editor, [110., 130.], NONE);
    pull(&mut editor, [1., 0.], [-150., 0.], NONE);
    let out = editor.scene().write(&note, STAMP).unwrap();
    assert!(out.contains(&format!("{line} ^Tx81kLpQ")), "{out}");
    let read = Scene::read(&out).unwrap();
    let text = read.elements.iter().find(|one| one.id == "Tx81kLpQ");
    assert_eq!(field(text.unwrap(), "rawText"), line);
    assert_eq!(field(text.unwrap(), "originalText"), "Revisão 🚀");

    editor.pointer(Event::Enter, NONE);
    assert_eq!(editor.typing().unwrap().original, line);
    editor.commit("outro [[Nota]]");
    let out = editor.scene().write(&note, STAMP).unwrap();
    assert!(out.contains("outro [[Nota]] ^Tx81kLpQ"), "{out}");
    assert!(!out.contains(line), "{out}");
    let read = Scene::read(&out).unwrap();
    let text = read.elements.iter().find(|one| one.id == "Tx81kLpQ");
    assert_eq!(field(text.unwrap(), "rawText"), "outro [[Nota]]");
}

#[test]
fn a_handle_pulled_and_put_back_changes_nothing() {
    // As medidas e a quebra do arquivo não são as que daríamos.
    let mut editor = stamped(labelled(json!({ "text": "o\ni", "x": 3 })));
    click(&mut editor, [0., 50.], NONE);
    let before = editor.scene().clone();
    let from = grip(&editor, Grip::Size([1., 1.]));
    down(&mut editor, from, NONE, 1);
    to(&mut editor, [from[0] + 40., from[1] + 40.], NONE);
    assert_ne!(editor.scene(), &before);
    to(&mut editor, from, NONE);
    assert!(!up(&mut editor).done);
    assert_eq!(editor.scene(), &before);
}

#[test]
fn a_very_narrow_shape_does_not_stack_the_letters() {
    let mut editor = stamped(shape("rectangle"));
    write_at(&mut editor, [100., 50.], "oi");
    pull(&mut editor, [1., 0.], [-192., 0.], NONE);
    let around = element(&editor, "a");
    assert_eq!((around.width, around.height), (8., 100.));
    assert_eq!(field(written_text(&editor), "text"), "oi");
}

#[test]
fn composing_a_long_text_again_measures_nothing() {
    let words: Vec<String> = (0..200).map(|ix| format!("medida{ix}")).collect();
    let long = format!("{} 🚀", words.join(" "));
    // Helvetica: uma família do sistema.
    let mut editor = stamped(labelled(json!({ "fontFamily": 2 })));
    double_click(&mut editor, [100., 50.]);
    let compose = || {
        let (start, before) = (Instant::now(), MEASURED.get());
        let (text, _) = editor.preview(&long).unwrap();
        assert!(field(&text, "text").contains('\n'));
        (MEASURED.get() - before, start.elapsed())
    };
    let (first, cold) = compose();
    let (second, warm) = compose();
    println!("200 palavras: {first} medidas em {cold:?}; de novo em {warm:?}");
    // Cada palavra uma vez, mais o espaço e a linha do emoji.
    assert!((200..=220).contains(&first), "{first}");
    assert_eq!(second, 0);
}
