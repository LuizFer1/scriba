//! O estilo, as camadas, os grupos, as cópias, o preso e o alinhamento.

use super::super::{Align, Command, Layering, Prop, Tool};
use super::*;

/// A cena gravada por cima de `original`, e os ids na ordem do arquivo.
fn saved(editor: &Editor, original: &str) -> (Scene, Vec<String>) {
    let stamp = Stamp {
        updated: 9,
        nonce: 3,
    };
    let out = editor.scene().write(original, stamp).unwrap();
    let scene = Scene::read(&out).unwrap();
    let ids = scene.elements.iter().map(|one| one.id.clone()).collect();
    (scene, ids)
}

fn key(element: &Element) -> &str {
    element.raw["index"].as_str().unwrap()
}

fn three() -> Value {
    let one = |id, x, index| rect(id, [x, x, 20., 20.], json!({ "index": index }));
    json!([one("a", 0., "a0"), one("b", 40., "a1"), one("c", 80., "a2")])
}

fn all_of(editor: &mut Editor) {
    drag(editor, [-50., -50.], [400., 400.], NONE);
}

#[test]
fn everything_chosen_leaves_out_what_a_click_does_not_take() {
    let [shape, label] = labelled("d", "t", 120., 0., json!({}));
    let mut editor = editor(json!([
        rect("a", [0., 0., 20., 20.], json!({})),
        rect("preso", [40., 0., 20., 20.], json!({ "locked": true })),
        rect("apagado", [80., 0., 20., 20.], json!({ "isDeleted": true })),
        shape,
        label,
    ]));
    let changes = editor.run(Command::SelectAll);
    assert!(!changes.done && changes.elements.is_empty());
    let chosen: Vec<&str> = editor.selected().map(|one| one.id.as_str()).collect();
    assert_eq!(chosen, ["a", "d"]);
}

#[test]
fn a_color_given_to_many_is_one_change() {
    let mut editor = editor(three());
    all_of(&mut editor);
    let changes = editor.set(Prop::Stroke, json!("#e03131"));
    assert_eq!(changes.elements, [0, 1, 2]);
    assert!(changes.done);
    assert!(
        editor
            .scene()
            .elements
            .iter()
            .all(|one| one.stroke_color == "#e03131")
    );
}

#[test]
fn the_panel_shows_what_fits_and_marks_only_what_is_equal() {
    let mut editor = editor(json!([
        rect("a", [0., 0., 20., 20.], json!({ "strokeWidth": 1 })),
        { "id": "s", "type": "arrow", "x": 40, "y": 40, "width": 20, "height": 0,
          "points": [[0, 0], [20, 0]], "strokeWidth": 4 },
    ]));
    let asked = [Prop::Width, Prop::Fill, Prop::StartHead, Prop::Font];
    assert!(editor.properties(&asked).is_empty());
    all_of(&mut editor);
    let found = editor.properties(&asked);
    let expected = [
        (Prop::Width, None),
        (Prop::Fill, Some(json!("solid"))),
        (Prop::StartHead, Some(Value::Null)),
    ];
    assert_eq!(found, expected);
}

#[test]
fn the_last_style_goes_to_the_next_element_also_after_reading_again() {
    let mut old = editor(json!([]));
    old.choose(Tool::Ellipse);
    old.set(Prop::Width, json!(4));
    let mut new = editor(json!([]));
    new.keep(&old, false);
    assert_eq!(
        new.properties(&[Prop::Width]),
        [(Prop::Width, Some(json!(4)))]
    );
    drag(&mut new, [0., 0.], [50., 50.], NONE);
    assert_eq!(new.scene().elements[0].stroke_width, 4.);
}

#[test]
fn a_font_goes_to_the_text_inside_the_shape_which_is_composed_again() {
    let mut editor = editor(json!([
        rect("a", [0., 0., 200., 30.], json!({ "boundElements": [{ "type": "text", "id": "t" }] })),
        { "id": "t", "type": "text", "x": 5, "y": 2, "width": 20, "height": 25,
          "text": "oi", "originalText": "oi", "fontSize": 20, "fontFamily": 5,
          "containerId": "a", "textAlign": "center", "verticalAlign": "middle" },
    ]));
    click(&mut editor, [100., 15.], NONE);
    let changes = editor.set(Prop::Size, json!(36));
    assert_eq!(changes.elements, [0, 1]);
    assert_eq!(element(&editor, "t").height, 45.);
    assert!(element(&editor, "a").height >= 55.);
    editor.set(Prop::Font, json!(8));
    let text = element(&editor, "t");
    assert_eq!(text.raw["fontFamily"].as_i64(), Some(8));
    assert_eq!(text.raw["lineHeight"], json!(1.25));
}

#[test]
fn the_order_in_the_file_is_the_one_on_screen() {
    let original = text(three());
    for (to, expected) in [
        (Layering::Front, ["b", "c", "a"]),
        (Layering::Forward, ["b", "a", "c"]),
    ] {
        let mut editor = editor(three());
        click(&mut editor, [10., 10.], NONE);
        let changes = editor.run(Command::Layer(to));
        assert!(changes.order.is_some() && changes.done);
        assert_eq!(chosen(&editor), ["a"]);
        let (scene, ids) = saved(&editor, &original);
        assert_eq!(ids, expected);
        let keys: Vec<&str> = scene.elements.iter().map(key).collect();
        assert!(keys.windows(2).all(|two| two[0] < two[1]), "{keys:?}");
        // Só quem mudou de lugar ganha chave nova.
        assert_eq!(key(&scene.elements[0]), "a1");
    }
    let mut editor = editor(three());
    click(&mut editor, [90., 90.], NONE);
    editor.run(Command::Layer(Layering::Back));
    assert_eq!(saved(&editor, &original).1, ["c", "a", "b"]);
    assert_eq!(key(&editor.scene().elements[0]), "Zz");
    editor.run(Command::Layer(Layering::Backward));
    assert_eq!(saved(&editor, &original).1, ["c", "a", "b"]);
}

#[test]
fn a_step_passes_the_whole_group_above() {
    let group = json!({ "groupIds": ["g"] });
    let mut editor = editor(json!([
        rect("a", [0., 0., 20., 20.], json!({})),
        rect("b", [40., 40., 20., 20.], group.clone()),
        rect("c", [80., 80., 20., 20.], group),
    ]));
    click(&mut editor, [10., 10.], NONE);
    editor.run(Command::Layer(Layering::Forward));
    let ids: Vec<&str> = editor
        .scene()
        .elements
        .iter()
        .map(|one| one.id.as_str())
        .collect();
    assert_eq!(ids, ["b", "c", "a"]);
}

#[test]
fn grouping_joins_the_elements_and_ungrouping_splits_them() {
    let mut editor = editor(three());
    click(&mut editor, [10., 10.], NONE);
    click(&mut editor, [90., 90.], SHIFT);
    assert!(editor.run(Command::Group).done);
    // Os dois ficam juntos na altura do mais alto.
    assert_eq!(chosen(&editor), ["a", "c"]);
    let ids: Vec<&str> = editor
        .scene()
        .elements
        .iter()
        .map(|one| one.id.as_str())
        .collect();
    assert_eq!(ids, ["b", "a", "c"]);
    let group = element(&editor, "a").group_ids.clone();
    assert_eq!(group.len(), 1);
    assert_eq!(element(&editor, "c").group_ids, group);
    assert!(editor.run(Command::Ungroup).done);
    assert!(
        editor
            .scene()
            .elements
            .iter()
            .all(|one| one.group_ids.is_empty())
    );
}

/// Um grupo com uma forma com texto e uma seta presa nela e noutra de fora.
fn linked() -> Value {
    json!([
        rect("a", [0., 0., 100., 50.], json!({
            "groupIds": ["g"], "index": "a0",
            "boundElements": [{ "type": "text", "id": "t" }, { "type": "arrow", "id": "s" }],
        })),
        { "id": "t", "type": "text", "x": 5, "y": 5, "width": 20, "height": 25, "text": "oi",
          "containerId": "a", "groupIds": ["g"], "index": "a1" },
        { "id": "s", "type": "arrow", "x": 100, "y": 25, "width": 100, "height": 0,
          "points": [[0, 0], [100, 0]], "groupIds": ["g"], "index": "a2",
          "startBinding": { "elementId": "a" }, "endBinding": { "elementId": "fora" } },
    ])
}

#[test]
fn a_duplicated_group_has_new_ids_and_keeps_its_inner_links() {
    let mut editor = editor(linked());
    click(&mut editor, [50., 25.], NONE);
    assert!(editor.run(Command::Duplicate).done);
    let all = &editor.scene().elements;
    assert_eq!(all.len(), 6);
    let [shape, label, arrow] = [&all[3], &all[4], &all[5]];
    for copy in [shape, label, arrow] {
        assert!(all[..3].iter().all(|one| one.id != copy.id));
        assert_eq!(copy.group_ids, shape.group_ids);
        assert_ne!(copy.group_ids, ["g"]);
    }
    assert_eq!(label.id.len(), 8);
    assert_eq!(label.container_id(), Some(shape.id.as_str()));
    let bound: Vec<&str> = shape
        .bound_elements
        .iter()
        .map(|one| one["id"].as_str().unwrap())
        .collect();
    assert_eq!(bound, [label.id.as_str(), arrow.id.as_str()]);
    assert_eq!(arrow.raw["startBinding"]["elementId"], json!(shape.id));
    assert_eq!(arrow.raw["endBinding"], Value::Null);
    assert_eq!([shape.x, shape.y], [10., 10.]);
    assert!(key(shape) > "a2" && key(label) > key(shape) && key(arrow) > key(label));
    let copies = [shape, label, arrow].map(|one| one.id.clone());
    assert_eq!(chosen(&editor), copies);
}

#[test]
fn dragging_with_alt_takes_copies_and_escape_drops_them() {
    let mut editor = editor(three());
    drag(&mut editor, [10., 10.], [110., 10.], ALT);
    assert_eq!(editor.scene().elements.len(), 4);
    assert_eq!(element(&editor, "a").x, 0.);
    assert_eq!(editor.selected().next().unwrap().x, 100.);

    down(&mut editor, [50., 50.], ALT, 1);
    to(&mut editor, [50., 150.], ALT);
    assert_eq!(editor.scene().elements.len(), 5);
    editor.pointer(Event::Cancel, NONE);
    assert_eq!(editor.scene().elements.len(), 4);
    assert_eq!(chosen(&editor), ["b"]);
}

#[test]
fn a_locked_element_does_not_move_and_the_same_shortcut_frees_it() {
    let mut editor = editor(three());
    click(&mut editor, [10., 10.], NONE);
    editor.run(Command::Lock);
    assert!(element(&editor, "a").locked);
    assert!(editor.grips(CAMERA.zoom).is_empty());
    drag(&mut editor, [10., 10.], [200., 10.], NONE);
    assert_eq!(element(&editor, "a").x, 0.);
    assert!(chosen(&editor).is_empty());
    editor.run(Command::Lock);
    assert!(!element(&editor, "a").locked);
    assert_eq!(chosen(&editor), ["a"]);
}

#[test]
fn aligning_takes_the_edge_of_all() {
    for (axis, side, expected) in [(0, -1., 0.), (0, 1., 80.), (1, -1., 0.), (1, 1., 80.)] {
        let mut editor = editor(three());
        all_of(&mut editor);
        editor.run(Command::Align(Align { axis, side }));
        for one in &editor.scene().elements {
            assert_eq!([one.x, one.y][axis], expected, "{axis} {side}");
        }
    }
}

/// Uma forma de 100 por 50 em `x` e o texto dela, a 40 da borda.
fn labelled(id: &str, label: &str, x: f64, y: f64, more: Value) -> [Value; 2] {
    let bound = json!({ "boundElements": [{ "type": "text", "id": label }] });
    let mut shape = rect(id, [x, y, 100., 50.], bound);
    let mut text = json!({ "id": label, "type": "text", "x": x + 40., "y": y + 12., "width": 20,
        "height": 25, "text": "oi", "containerId": id });
    for element in [&mut shape, &mut text] {
        for (key, value) in more.as_object().into_iter().flatten() {
            element[key] = value.clone();
        }
    }
    [shape, text]
}

fn align_left(editor: &mut Editor) {
    editor.run(Command::Align(Align { axis: 0, side: -1. }));
}

/// A forma `id` está em `x` e o texto `label` continua a 40 dela.
fn kept(editor: &Editor, id: &str, label: &str, x: f64) {
    assert_eq!(element(editor, id).x, x, "{id}");
    assert_eq!(element(editor, label).x, x + 40., "{label}");
}

#[test]
fn aligning_after_ungrouping_moves_each_label_once() {
    let group = json!({ "groupIds": ["g"] });
    let [a, t] = labelled("a", "t", 0., 0., group.clone());
    let [b, u] = labelled("b", "u", 200., 100., group);
    let mut editor = editor(json!([a, t, b, u]));
    click(&mut editor, [10., 10.], NONE);
    editor.run(Command::Ungroup);
    align_left(&mut editor);
    kept(&editor, "a", "t", 0.);
    kept(&editor, "b", "u", 0.);
}

#[test]
fn aligning_what_was_just_freed_moves_each_label_once() {
    let held = json!({ "locked": true });
    let [a, t] = labelled("a", "t", 0., 0., held.clone());
    let [b, u] = labelled("b", "u", 200., 100., held);
    let mut editor = editor(json!([a, t, b, u]));
    editor.run(Command::Lock);
    assert!(editor.scene().elements.iter().all(|one| !one.locked));
    assert_eq!(chosen(&editor), ["a", "b"]);
    align_left(&mut editor);
    kept(&editor, "a", "t", 0.);
    kept(&editor, "b", "u", 0.);
}

#[test]
fn aligning_a_frame_takes_what_is_in_it_once() {
    let [mut child, label] = labelled("c", "t", 120., 20., json!({}));
    child["frameId"] = json!("f");
    let mut editor = editor(json!([
        { "id": "f", "type": "frame", "x": 100, "y": 0, "width": 200, "height": 200 },
        child,
        label,
        rect("o", [0., 300., 20., 20.], json!({})),
    ]));
    all_of(&mut editor);
    align_left(&mut editor);
    assert_eq!(element(&editor, "f").x, 0.);
    kept(&editor, "c", "t", 20.);
}
