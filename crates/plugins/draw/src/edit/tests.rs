//! Cada gesto com eventos simulados. O ponteiro é dado em pixels de tela e passa
//! por uma câmera com zoom e deslocamento, como no quadro.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use serde_json::{Value, json};

use super::{Changes, Editor, Event, Grip, Modifiers, Point, Quad};
use crate::Camera;
use crate::scene::{Element, Scene, Stamp};

mod binding;
mod command;
mod history;
mod style;
mod text;
mod tools;

const CAMERA: Camera = Camera {
    zoom: 2.,
    pan: [30., -40.],
};
const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    ctrl: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    alt: false,
    ctrl: false,
};
const ALT: Modifiers = Modifiers {
    shift: false,
    alt: true,
    ctrl: false,
};

fn text(elements: Value) -> String {
    json!({ "type": "excalidraw", "version": 2, "elements": elements }).to_string()
}

fn editor(elements: Value) -> Editor {
    Editor::new(Scene::read(&text(elements)).unwrap())
}

/// Um retângulo cheio, com os campos de `more` por cima.
fn rect(id: &str, [x, y, w, h]: [f64; 4], more: Value) -> Value {
    let mut element = json!({
        "id": id, "type": "rectangle", "x": x, "y": y, "width": w, "height": h,
        "backgroundColor": "#a5d8ff",
    });
    let fields = more.as_object().into_iter().flatten();
    for (key, value) in fields {
        element[key] = value.clone();
    }
    element
}

fn down(editor: &mut Editor, at: Point, modifiers: Modifiers, clicks: usize) {
    let event = Event::Down {
        at: CAMERA.to_scene(screen(at)),
        zoom: CAMERA.zoom,
        clicks,
    };
    editor.pointer(event, modifiers);
}

/// Onde um ponto da cena aparece.
fn screen(at: Point) -> Point {
    [0, 1].map(|axis| at[axis] * CAMERA.zoom + CAMERA.pan[axis])
}

fn to(editor: &mut Editor, at: Point, modifiers: Modifiers) -> Changes {
    let at = CAMERA.to_scene(screen(at));
    editor.pointer(Event::Move { at }, modifiers)
}

fn up(editor: &mut Editor) -> Changes {
    editor.pointer(Event::Up, NONE)
}

fn click(editor: &mut Editor, at: Point, modifiers: Modifiers) {
    down(editor, at, modifiers, 1);
    up(editor);
}

fn drag(editor: &mut Editor, from: Point, end: Point, modifiers: Modifiers) -> Changes {
    down(editor, from, modifiers, 1);
    to(editor, end, modifiers);
    up(editor)
}

fn chosen(editor: &Editor) -> Vec<String> {
    editor.selected().map(|one| one.id.clone()).collect()
}

fn element<'a>(editor: &'a Editor, id: &str) -> &'a Element {
    let elements = &editor.scene().elements;
    elements.iter().find(|one| one.id == id).unwrap()
}

/// A alça do lado `side`, na cena.
fn grip(editor: &Editor, wanted: Grip) -> Point {
    let grips = editor.grips(CAMERA.zoom);
    grips.iter().find(|(grip, _)| *grip == wanted).unwrap().1
}

fn pull(editor: &mut Editor, side: Point, by: Point, modifiers: Modifiers) {
    let from = grip(editor, Grip::Size(side));
    drag(editor, from, [from[0] + by[0], from[1] + by[1]], modifiers);
}

fn near(a: Point, b: Point) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

fn bounds(element: &Element) -> [f64; 4] {
    [element.x, element.y, element.width, element.height]
}

#[test]
fn a_shape_without_background_is_taken_by_the_edge_and_a_filled_one_inside() {
    let hollow = json!({ "backgroundColor": "transparent" });
    for kind in ["rectangle", "diamond", "ellipse"] {
        let mut more = hollow.clone();
        more["type"] = kind.into();
        let mut editor = editor(json!([rect("a", [0., 0., 200., 100.], more)]));
        click(&mut editor, [100., 50.], NONE);
        assert!(chosen(&editor).is_empty(), "{kind} por dentro");
        // O meio de cima é borda nas três, e a folga é de 10 px de tela.
        click(&mut editor, [100., -5.5], NONE);
        assert_eq!(chosen(&editor), ["a"], "{kind} pela borda");
        editor.pointer(Event::Cancel, NONE);
        click(&mut editor, [100., -7.], NONE);
        assert!(chosen(&editor).is_empty(), "{kind} longe");
    }
    let mut editor = editor(json!([rect("a", [0., 0., 200., 100.], json!({}))]));
    click(&mut editor, [100., 50.], NONE);
    assert_eq!(chosen(&editor), ["a"]);
}

#[test]
fn lines_are_taken_along_the_path_and_locked_or_deleted_elements_are_not() {
    let points = json!([[0, 0], [100, 80], [200, 0]]);
    let mut editor = editor(json!([
        { "id": "curva", "type": "arrow", "x": 0, "y": 0, "points": points, "roundness": { "type": 2 } },
        rect("preso", [300., 0., 50., 50.], json!({ "locked": true })),
        rect("ido", [400., 0., 50., 50.], json!({ "isDeleted": true })),
    ]));
    // Entre dois pontos a curva passa acima da reta.
    click(&mut editor, [50., 50.], NONE);
    assert_eq!(chosen(&editor), ["curva"]);
    editor.pointer(Event::Cancel, NONE);
    for at in [[325., 25.], [425., 25.], [100., 0.]] {
        click(&mut editor, at, NONE);
        assert!(chosen(&editor).is_empty(), "{at:?}");
    }
}

#[test]
fn a_turned_element_is_taken_where_it_shows() {
    let turned = json!({ "angle": FRAC_PI_2 });
    let mut editor = editor(json!([rect("a", [0., 40., 200., 20.], turned)]));
    click(&mut editor, [10., 50.], NONE);
    assert!(chosen(&editor).is_empty());
    click(&mut editor, [100., 130.], NONE);
    assert_eq!(chosen(&editor), ["a"]);
}

#[test]
fn moving_and_coming_back_gives_the_same_numbers() {
    let mut editor = editor(json!([rect(
        "a",
        [0.1, 0.2, 100.3, 50.7],
        json!({ "angle": 0.3 })
    ),]));
    let before = element(&editor, "a").clone();
    down(&mut editor, [50., 25.], NONE, 1);
    // Um tremido não arrasta.
    assert!(to(&mut editor, [51., 25.], NONE).elements.is_empty());
    let changes = to(&mut editor, [57.3, 31.9], NONE);
    assert_eq!(changes.elements, [0]);
    assert!(changes.shift.is_some_and(|by| near(by, [7.3, 6.9])));
    assert!(near(
        [element(&editor, "a").x, element(&editor, "a").y],
        [7.4, 7.1]
    ));
    to(&mut editor, [50., 25.], NONE);
    assert!(!up(&mut editor).done);
    assert_eq!(element(&editor, "a"), &before);

    assert!(drag(&mut editor, [50., 25.], [60., 25.], NONE).done);
    assert!(near(
        [element(&editor, "a").x, element(&editor, "a").y],
        [10.1, 0.2]
    ));
}

#[test]
fn escape_gives_the_scene_back_and_then_drops_the_selection() {
    let mut editor = editor(json!([rect("a", [0., 0., 100., 50.], json!({}))]));
    let before = editor.scene().clone();
    down(&mut editor, [50., 25.], NONE, 1);
    to(&mut editor, [90., 90.], NONE);
    assert_ne!(editor.scene(), &before);
    assert_eq!(editor.pointer(Event::Cancel, NONE).elements, [0]);
    assert_eq!(editor.scene(), &before);
    assert!(!editor.busy() && !up(&mut editor).done);
    assert_eq!(chosen(&editor), ["a"]);
    editor.pointer(Event::Cancel, NONE);
    assert!(chosen(&editor).is_empty());
}

#[test]
fn shift_adds_and_removes_and_the_lasso_takes_what_is_whole_inside() {
    let mut editor = editor(json!([
        rect("a", [0., 0., 50., 50.], json!({})),
        rect("b", [100., 0., 50., 50.], json!({})),
        rect("c", [200., 0., 50., 50.], json!({})),
    ]));
    click(&mut editor, [25., 25.], NONE);
    click(&mut editor, [125., 25.], SHIFT);
    assert_eq!(chosen(&editor), ["a", "b"]);
    click(&mut editor, [25., 25.], SHIFT);
    assert_eq!(chosen(&editor), ["b"]);

    down(&mut editor, [-20., -20.], NONE, 1);
    to(&mut editor, [210., 60.], NONE);
    assert!(editor.lasso().is_some());
    assert_eq!(chosen(&editor), ["a", "b"]);
    up(&mut editor);
    assert!(editor.lasso().is_none());

    // Com Shift o laço soma.
    drag(&mut editor, [190., -20.], [260., 60.], SHIFT);
    assert_eq!(chosen(&editor), ["a", "b", "c"]);
    // Um clique em um dos escolhidos fica só com ele.
    click(&mut editor, [125., 25.], NONE);
    assert_eq!(chosen(&editor), ["b"]);
    // Entre os elementos a caixa da escolha também arrasta.
    drag(&mut editor, [-20., -20.], [210., 60.], NONE);
    drag(&mut editor, [75., 25.], [75., 125.], NONE);
    assert_eq!(
        (element(&editor, "a").y, element(&editor, "b").y),
        (100., 100.)
    );
}

#[test]
fn a_group_is_taken_whole_and_a_double_click_goes_into_it() {
    let groups = |ids: &[&str]| json!({ "groupIds": ids });
    let mut editor = editor(json!([
        rect("a", [0., 0., 50., 50.], groups(&["dentro", "fora"])),
        rect("b", [100., 0., 50., 50.], groups(&["dentro", "fora"])),
        rect("c", [200., 0., 50., 50.], groups(&["fora"])),
    ]));
    click(&mut editor, [25., 25.], NONE);
    assert_eq!(chosen(&editor), ["a", "b", "c"]);
    down(&mut editor, [25., 25.], NONE, 2);
    up(&mut editor);
    assert_eq!(chosen(&editor), ["a", "b"]);
    // Dentro do grupo de fora, o que não é do de dentro é escolhido sozinho.
    click(&mut editor, [225., 25.], NONE);
    assert_eq!(chosen(&editor), ["c"]);
    click(&mut editor, [25., 25.], NONE);
    down(&mut editor, [25., 25.], NONE, 2);
    up(&mut editor);
    assert_eq!(chosen(&editor), ["a"]);
    // Fora do grupo em que se entrou, o clique volta a pegar o grupo inteiro.
    click(&mut editor, [225., 25.], NONE);
    assert_eq!(chosen(&editor), ["a", "b", "c"]);
}

#[test]
fn a_handle_resizes_and_keeps_the_other_side() {
    let start = [10., 20., 100., 50.];
    let cases = [
        ([1., 1.], [20., 30.], NONE, [10., 20., 120., 80.]),
        ([-1., -1.], [20., 10.], NONE, [30., 30., 80., 40.]),
        ([1., 0.], [50., 40.], NONE, [10., 20., 150., 50.]),
        // Shift mantém a proporção; Alt cresce pelo centro.
        ([1., 1.], [100., 0.], SHIFT, [10., 20., 200., 100.]),
        ([1., 0.], [50., 0.], ALT, [-40., 20., 200., 50.]),
        ([0., 1.], [0., 50.], SHIFT, [-40., 20., 200., 100.]),
        // Passando do lado parado, a forma fica do outro lado dele.
        ([1., 0.], [-150., 0.], NONE, [-40., 20., 50., 50.]),
    ];
    for (side, by, modifiers, expected) in cases {
        let mut editor = editor(json!([rect("a", start, json!({}))]));
        click(&mut editor, [50., 40.], NONE);
        pull(&mut editor, side, by, modifiers);
        let found = bounds(element(&editor, "a"));
        let same = found
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 1e-9);
        assert!(same, "{side:?} {by:?} {modifiers:?}: {found:?}");
    }
}

#[test]
fn resizing_a_turned_element_keeps_the_opposite_corner_where_it_was() {
    let turned = json!({ "angle": FRAC_PI_4 });
    let mut editor = editor(json!([rect("a", [0., 0., 100., 50.], turned)]));
    click(&mut editor, [50., 25.], NONE);
    let fixed = Quad::of(element(&editor, "a")).corners()[0];
    pull(&mut editor, [1., 1.], [30., 60.], NONE);
    let grown = Quad::of(element(&editor, "a"));
    assert!(near(grown.corners()[0], fixed), "{:?}", grown.corners()[0]);
    assert!(grown.half[0] > 50. && grown.half[1] > 25.);
    assert_eq!(grown.angle, FRAC_PI_4);
}

#[test]
fn small_boxes_have_no_side_handles() {
    let mut editor = editor(json!([rect("a", [0., 0., 10., 100.], json!({}))]));
    click(&mut editor, [5., 50.], NONE);
    let grips = editor.grips(CAMERA.zoom);
    let sides: Vec<Grip> = grips.iter().map(|(grip, _)| *grip).collect();
    assert_eq!(sides.len(), 7);
    assert!(sides.contains(&Grip::Size([1., 0.])) && !sides.contains(&Grip::Size([0., 1.])));
}

#[test]
fn several_grow_by_the_same_factor_with_their_points_and_letters() {
    let mut editor = editor(json!([
        { "id": "l", "type": "line", "x": 0, "y": 0, "width": 40, "height": 20, "points": [[0, 0], [40, 20]] },
        { "id": "t", "type": "text", "x": 60, "y": 60, "width": 40, "height": 40, "fontSize": 20, "text": "oi" },
    ]));
    drag(&mut editor, [-30., -30.], [150., 150.], NONE);
    pull(&mut editor, [1., 1.], [100., 0.], NONE);
    let line = element(&editor, "l");
    assert_eq!(bounds(line), [0., 0., 80., 40.]);
    assert_eq!(line.raw["points"], json!([[0., 0.], [80., 40.]]));
    let letters = element(&editor, "t");
    assert_eq!(bounds(letters), [120., 120., 80., 80.]);
    assert_eq!(letters.raw["fontSize"], json!(40.));
}

#[test]
fn the_round_handle_turns_and_shift_snaps_to_fifteen_degrees() {
    let mut editor = editor(json!([rect("a", [0., 0., 100., 50.], json!({}))]));
    click(&mut editor, [50., 25.], NONE);
    let from = grip(&editor, Grip::Turn);
    // Do alto do centro para a direita dele: um quarto de volta.
    drag(&mut editor, from, [200., 25.], NONE);
    let turned = element(&editor, "a");
    assert!((turned.angle - FRAC_PI_2).abs() < 1e-9, "{}", turned.angle);
    assert!(near([turned.x, turned.y], [0., 0.]));

    let from = grip(&editor, Grip::Turn);
    drag(&mut editor, from, [190., 62.], SHIFT);
    let steps = element(&editor, "a").angle / (PI / 12.);
    assert!((steps - steps.round()).abs() < 1e-9 && steps.round() != 6.);
}

#[test]
fn several_turn_around_the_middle_of_all() {
    let mut editor = editor(json!([
        rect("a", [0., 0., 20., 20.], json!({})),
        rect("b", [80., 0., 20., 20.], json!({})),
    ]));
    drag(&mut editor, [-30., -30.], [150., 50.], NONE);
    let from = grip(&editor, Grip::Turn);
    drag(&mut editor, from, [100., 10.], NONE);
    let [a, b] = ["a", "b"].map(|id| element(&editor, id));
    assert!(near([a.x, a.y], [40., -40.]), "{:?}", [a.x, a.y]);
    assert!(near([b.x, b.y], [40., 40.]), "{:?}", [b.x, b.y]);
    assert!((a.angle - FRAC_PI_2).abs() < 1e-9 && a.angle == b.angle);
}

#[test]
fn a_shape_takes_the_text_inside_it() {
    let inside = json!({ "id": "t", "type": "text", "containerId": "a", "x": 30, "y": 15, "width": 40, "height": 20, "fontSize": 16 });
    let shape = rect(
        "a",
        [0., 0., 100., 50.],
        json!({ "backgroundColor": "transparent" }),
    );
    let mut editor = editor(json!([shape, inside]));
    // O texto escrito na forma conta como ela.
    drag(&mut editor, [50., 25.], [60., 45.], NONE);
    assert_eq!(chosen(&editor), ["a"]);
    assert_eq!(bounds(element(&editor, "t")), [40., 35., 40., 20.]);
    // Ao redimensionar, o texto fica no meio e a letra não muda.
    pull(&mut editor, [1., 1.], [100., 50.], NONE);
    assert_eq!(bounds(element(&editor, "a")), [10., 20., 200., 100.]);
    assert_eq!(bounds(element(&editor, "t")), [90., 60., 40., 20.]);
    assert_eq!(element(&editor, "t").raw["fontSize"], json!(16));
}

#[test]
fn a_frame_takes_what_is_in_it_and_does_not_turn() {
    let mut editor = editor(json!([
        { "id": "f", "type": "frame", "x": 0, "y": 0, "width": 200, "height": 200 },
        rect("a", [50., 50., 20., 20.], json!({ "frameId": "f" })),
    ]));
    click(&mut editor, [0., 100.], NONE);
    assert_eq!(chosen(&editor), ["f"]);
    assert!(
        editor
            .grips(CAMERA.zoom)
            .iter()
            .all(|(grip, _)| *grip != Grip::Turn)
    );
    drag(&mut editor, [0., 100.], [30., 100.], NONE);
    assert_eq!(element(&editor, "a").x, 80.);
}

#[test]
fn arrow_keys_move_one_unit_and_five_with_shift() {
    let mut editor = editor(json!([rect("a", [0., 0., 50., 50.], json!({}))]));
    let right = Event::Nudge { by: [1., 0.] };
    assert!(editor.pointer(right, NONE).elements.is_empty());
    click(&mut editor, [25., 25.], NONE);
    assert!(editor.pointer(right, NONE).done);
    editor.pointer(Event::Nudge { by: [0., -1.] }, SHIFT);
    assert_eq!(bounds(element(&editor, "a")), [1., -5., 50., 50.]);
}

#[test]
fn an_unknown_element_moves_and_keeps_its_fields() {
    let file = text(json!([
        { "id": "n", "type": "hologram", "x": 0, "y": 0, "width": 60, "height": 40, "depth": { "layers": [1, 2] }, "version": 3 },
    ]));
    let mut editor = Editor::new(Scene::read(&file).unwrap());
    assert!(drag(&mut editor, [30., 20.], [40., 25.], NONE).done);
    let stamp = Stamp {
        updated: 1,
        nonce: 2,
    };
    let written = editor.scene().write(&file, stamp).unwrap();
    let doc: Value = serde_json::from_str(&written).unwrap();
    let moved = &doc["elements"][0];
    assert_eq!((&moved["x"], &moved["y"]), (&json!(10), &json!(5)));
    assert_eq!(moved["type"], "hologram");
    assert_eq!(moved["depth"], json!({ "layers": [1, 2] }));
    assert_eq!(moved["version"], 4);
}

#[test]
fn the_selection_survives_reading_the_scene_again() {
    let elements = json!([rect("a", [0., 0., 50., 50.], json!({}))]);
    let mut first = editor(elements.clone());
    click(&mut first, [25., 25.], NONE);
    let mut again = editor(elements);
    again.keep(&first, false);
    assert_eq!(chosen(&again), ["a"]);
}

#[test]
fn a_click_goes_past_a_text_in_a_locked_shape_and_takes_one_whose_shape_is_gone() {
    let label = |container: &str| json!({ "id": "t", "type": "text", "containerId": container, "x": 10, "y": 10, "width": 40, "height": 20 });
    let mut locked = editor(json!([
        rect("livre", [0., 0., 100., 100.], json!({})),
        rect("presa", [0., 0., 100., 100.], json!({ "locked": true })),
        label("presa"),
    ]));
    click(&mut locked, [20., 20.], NONE);
    assert_eq!(chosen(&locked), ["livre"]);

    let gone = json!({ "isDeleted": true });
    let mut deleted = editor(json!([
        rect("ida", [0., 0., 100., 100.], gone),
        label("ida")
    ]));
    click(&mut deleted, [20., 20.], NONE);
    assert_eq!(chosen(&deleted), ["t"]);
}

#[test]
fn a_click_on_nothing_inside_the_box_also_leaves_the_group() {
    let groups = |ids: &[&str]| json!({ "groupIds": ids });
    let mut editor = editor(json!([
        rect("a", [0., 0., 50., 50.], groups(&["dentro", "fora"])),
        rect("b", [100., 0., 50., 50.], groups(&["dentro", "fora"])),
        rect("c", [200., 0., 50., 50.], groups(&["fora"])),
    ]));
    click(&mut editor, [25., 25.], NONE);
    down(&mut editor, [25., 25.], NONE, 2);
    up(&mut editor);
    assert_eq!(chosen(&editor), ["a", "b"]);
    click(&mut editor, [75., 25.], NONE);
    assert!(chosen(&editor).is_empty());
    click(&mut editor, [25., 25.], NONE);
    assert_eq!(chosen(&editor), ["a", "b", "c"]);
}

#[test]
fn escape_before_dragging_changes_nothing() {
    let mut editor = editor(json!([rect("a", [0., 0., 100., 50.], json!({}))]));
    down(&mut editor, [50., 25.], NONE, 1);
    assert!(editor.pointer(Event::Cancel, NONE).elements.is_empty());
    assert!(!editor.busy());
    assert_eq!(chosen(&editor), ["a"]);
}

#[test]
fn a_turned_arrow_takes_its_label_along_without_turning_it() {
    let mut editor = editor(json!([
        { "id": "s", "type": "arrow", "x": 0, "y": 0, "width": 100, "height": 0, "points": [[0, 0], [100, 0]] },
        { "id": "r", "type": "text", "containerId": "s", "x": 30, "y": -30, "width": 40, "height": 20 },
    ]));
    click(&mut editor, [10., 0.], NONE);
    assert_eq!(chosen(&editor), ["s"]);
    let from = grip(&editor, Grip::Turn);
    drag(&mut editor, from, [200., 0.], NONE);
    assert!((element(&editor, "s").angle - FRAC_PI_2).abs() < 1e-9);
    let label = element(&editor, "r");
    assert_eq!(label.angle, 0.);
    assert!(near([label.x, label.y], [50., -10.]), "{:?}", bounds(label));
}
