//! As setas presas: prender ao soltar, acompanhar a forma e soltar.

use std::f64::consts::FRAC_PI_4;

use super::super::outline::{around, nearest};
use super::super::{Align, Command, Tool};
use super::*;
use crate::paint::points;

const CTRL: Modifiers = Modifiers {
    shift: false,
    alt: false,
    ctrl: true,
};

/// Um quadrado de lado 100.
fn shape(id: &str, kind: &str, x: f64, angle: f64) -> Value {
    let more = json!({ "type": kind, "angle": angle, "text": "a", "fileId": "f" });
    rect(id, [x, 0., 100., 100.], more)
}

fn arrow(id: &str, at: Point, path: Value, more: Value) -> Value {
    let mut element = json!({
        "id": id, "type": "arrow", "x": at[0], "y": at[1], "points": path,
    });
    for (key, value) in more.as_object().into_iter().flatten() {
        element[key] = value.clone();
    }
    element
}

/// Desenha uma seta e devolve o id dela.
fn draw(editor: &mut Editor, from: Point, end: Point, modifiers: Modifiers) -> String {
    editor.choose(Tool::Arrow);
    down(editor, from, modifiers, 1);
    to(editor, end, modifiers);
    editor.pointer(Event::Up, modifiers);
    editor.scene().elements.last().unwrap().id.clone()
}

fn path(editor: &Editor, id: &str) -> Vec<Point> {
    let arrow = element(editor, id);
    let points = points(arrow).into_iter();
    points.map(|[x, y]| [arrow.x + x, arrow.y + y]).collect()
}

/// A distância do ponto ao contorno da forma.
fn away(editor: &Editor, id: &str, at: Point) -> f64 {
    let on = nearest(&around(element(editor, id), 0.), at);
    (on[0] - at[0]).hypot(on[1] - at[1])
}

/// A ponta está na folga; num canto a folga é um pouco maior.
#[track_caller]
fn touches(editor: &Editor, id: &str, at: Point) {
    let distance = away(editor, id, at);
    assert!(
        (4.75..=7.1).contains(&distance),
        "{id} a {distance} de {at:?}"
    );
}

fn bound<'a>(editor: &'a Editor, id: &str, key: &str) -> Option<&'a str> {
    element(editor, id).raw.get(key)?.get("elementId")?.as_str()
}

fn listed(editor: &Editor, id: &str) -> Vec<String> {
    let bound = element(editor, id).bound_elements.iter();
    bound
        .map(|one| one["id"].as_str().unwrap().to_owned())
        .collect()
}

fn two() -> Editor {
    editor(json!([
        shape("a", "rectangle", 0., 0.),
        shape("b", "rectangle", 300., 0.),
    ]))
}

#[test]
fn a_tip_follows_each_shape_straight_and_turned() {
    for kind in ["rectangle", "diamond", "ellipse", "text", "image"] {
        for angle in [0., FRAC_PI_4] {
            let mut editor = editor(json!([shape("a", kind, 200., angle)]));
            let id = draw(&mut editor, [0., 30.], [230., 30.], NONE);
            assert_eq!(bound(&editor, &id, "endBinding"), Some("a"), "{kind}");
            assert_eq!(listed(&editor, "a"), std::slice::from_ref(&id), "{kind}");
            touches(&editor, "a", path(&editor, &id)[1]);
            editor.pointer(Event::Cancel, NONE);

            // Mover.
            drag(&mut editor, [265., 70.], [265., 170.], NONE);
            assert_eq!(chosen(&editor), ["a"], "{kind} {angle}");
            assert_eq!(element(&editor, "a").y, 100., "{kind} {angle}");
            touches(&editor, "a", path(&editor, &id)[1]);
            assert_eq!(path(&editor, &id)[0], [0., 30.]);

            // Redimensionar.
            let from = grip(&editor, Grip::Size([1., 1.]));
            drag(&mut editor, from, [from[0] + 60., from[1] + 40.], NONE);
            touches(&editor, "a", path(&editor, &id)[1]);

            // Girar.
            let tip = path(&editor, &id)[1];
            let from = grip(&editor, Grip::Turn);
            drag(&mut editor, from, [from[0] + 90., from[1] + 50.], NONE);
            touches(&editor, "a", path(&editor, &id)[1]);
            assert_ne!(path(&editor, &id)[1], tip, "{kind} {angle}");
        }
    }
}

#[test]
fn an_arrow_bound_on_both_sides_comes_back_with_escape_and_undo() {
    let mut editor = two();
    let id = draw(&mut editor, [50., 50.], [350., 50.], NONE);
    assert_eq!(bound(&editor, &id, "startBinding"), Some("a"));
    assert_eq!(bound(&editor, &id, "endBinding"), Some("b"));
    let binding = &element(&editor, &id).raw["endBinding"];
    assert_eq!(binding["fixedPoint"], json!([0.5, 0.5]));
    assert_eq!(binding["mode"], "orbit");
    assert_eq!(path(&editor, &id), [[105., 50.], [295., 50.]]);
    let before = element(&editor, &id).clone();
    editor.pointer(Event::Cancel, NONE);

    down(&mut editor, [380., 20.], NONE, 1);
    let changes = to(&mut editor, [380., 220.], NONE);
    let place = editor.scene().elements.len() - 1;
    assert!(changes.shift.is_some() && changes.reshaped == [place]);
    assert!(changes.elements.contains(&place));
    let moved = path(&editor, &id);
    touches(&editor, "a", moved[0]);
    touches(&editor, "b", moved[1]);
    assert!(moved[1][1] > 150.);
    editor.pointer(Event::Cancel, NONE);
    assert_eq!(element(&editor, &id), &before);

    drag(&mut editor, [380., 20.], [380., 220.], NONE);
    assert_eq!(path(&editor, &id), moved);
    editor.run(Command::Undo);
    assert_eq!(element(&editor, &id), &before);
}

#[test]
fn control_far_and_one_shape_for_both_ends_leave_the_arrow_loose() {
    let mut editor = two();
    for (from, end, modifiers) in [
        ([50., 50.], [350., 50.], CTRL),
        ([150., 50.], [250., 50.], NONE),
        ([20., 50.], [80., 50.], NONE),
    ] {
        let id = draw(&mut editor, from, end, modifiers);
        assert_eq!(bound(&editor, &id, "startBinding"), None, "{from:?}");
        assert_eq!(bound(&editor, &id, "endBinding"), None, "{from:?}");
        assert_eq!(path(&editor, &id), [from, end]);
    }
    assert!(listed(&editor, "a").is_empty());

    // O contorno aparece só enquanto a ponta está perto.
    editor.choose(Tool::Arrow);
    down(&mut editor, [150., 50.], NONE, 1);
    to(&mut editor, [250., 50.], NONE);
    assert!(editor.tie_hint().is_none());
    to(&mut editor, [296., 50.], NONE);
    let (outline, tip) = editor.tie_hint().unwrap();
    assert_eq!(tip, [296., 50.]);
    // Afastado da forma por igual, também nos cantos.
    let gap = |&at: &Point| {
        let edge = nearest(&around(element(&editor, "b"), 0.), at);
        (at[0] - edge[0]).hypot(at[1] - edge[1])
    };
    let gaps: Vec<_> = outline.iter().map(gap).collect();
    assert!(
        gaps.iter().all(|gap| (gap - gaps[0]).abs() < 1e-6),
        "{gaps:?}"
    );
    to(&mut editor, [296., 50.], CTRL);
    assert!(editor.tie_hint().is_none());
}

#[test]
fn a_line_made_point_by_point_binds_too() {
    let mut editor = two();
    editor.choose(Tool::Arrow);
    click(&mut editor, [50., 50.], NONE);
    to(&mut editor, [350., 50.], NONE);
    click(&mut editor, [350., 50.], NONE);
    editor.pointer(Event::Finish, NONE);
    let id = editor.scene().elements.last().unwrap().id.clone();
    assert_eq!(bound(&editor, &id, "endBinding"), Some("b"));
    assert_eq!(path(&editor, &id), [[105., 50.], [295., 50.]]);
}

#[test]
fn erasing_a_shape_frees_the_arrow_and_erasing_the_arrow_frees_the_shapes() {
    let mut editor = two();
    let id = draw(&mut editor, [50., 50.], [350., 50.], NONE);
    editor.choose(Tool::Eraser);
    click(&mut editor, [380., 20.], NONE);
    assert!(element(&editor, "b").is_deleted);
    assert_eq!(element(&editor, &id).raw["endBinding"], Value::Null);
    assert_eq!(bound(&editor, &id, "startBinding"), Some("a"));
    assert!(listed(&editor, "b").is_empty());

    click(&mut editor, [200., 50.], NONE);
    assert!(element(&editor, &id).is_deleted);
    assert!(listed(&editor, "a").is_empty());
}

#[test]
fn an_arrow_taken_away_alone_is_freed_and_with_its_shapes_it_stays_bound() {
    let mut editor = two();
    let id = draw(&mut editor, [50., 50.], [350., 50.], NONE);
    let before = element(&editor, &id).clone();
    editor.pointer(Event::Cancel, NONE);
    down(&mut editor, [-20., -20.], NONE, 1);
    to(&mut editor, [450., 150.], NONE);
    up(&mut editor);
    editor.pointer(Event::Nudge { by: [0., 1.] }, NONE);
    let after = element(&editor, &id);
    assert_eq!(after.raw["points"], before.raw["points"]);
    assert_eq!(after.raw["endBinding"], before.raw["endBinding"]);
    assert_eq!((after.x, after.y), (before.x, before.y + 1.));

    editor.pointer(Event::Cancel, NONE);
    click(&mut editor, [200., 51.], NONE);
    assert_eq!(chosen(&editor), std::slice::from_ref(&id));
    editor.pointer(Event::Nudge { by: [0., 1.] }, SHIFT);
    for key in ["startBinding", "endBinding"] {
        assert_eq!(element(&editor, &id).raw[key], Value::Null);
    }
    assert!(listed(&editor, "a").is_empty() && listed(&editor, "b").is_empty());
    assert_eq!(element(&editor, &id).y, before.y + 6.);
}

#[test]
fn aligning_the_shapes_with_their_arrow_keeps_it_bound() {
    let mut editor = editor(json!([
        shape("a", "rectangle", 0., 0.),
        rect("b", [300., 100., 100., 100.], json!({})),
    ]));
    let id = draw(&mut editor, [50., 50.], [350., 150.], NONE);
    editor.pointer(Event::Cancel, NONE);
    down(&mut editor, [-20., -20.], NONE, 1);
    to(&mut editor, [450., 250.], NONE);
    up(&mut editor);
    editor.run(Command::Align(Align { axis: 1, side: -1. }));

    assert_eq!((element(&editor, "a").y, element(&editor, "b").y), (0., 0.));
    assert_eq!(bound(&editor, &id, "startBinding"), Some("a"));
    assert_eq!(bound(&editor, &id, "endBinding"), Some("b"));
    for shape in ["a", "b"] {
        assert_eq!(listed(&editor, shape), std::slice::from_ref(&id));
    }
    touches(&editor, "a", path(&editor, &id)[0]);
    touches(&editor, "b", path(&editor, &id)[1]);
}

#[test]
fn a_tip_pulled_by_a_handle_binds_and_the_one_left_in_place_stays_bound() {
    let mut editor = two();
    let id = draw(&mut editor, [200., 50.], [350., 50.], NONE);
    let end = path(&editor, &id)[1];
    let side = Grip::Size([-1., -1.]);
    let kept = |editor: &Editor| {
        assert_eq!(bound(editor, &id, "endBinding"), Some("b"));
        assert_eq!(listed(editor, "b"), std::slice::from_ref(&id));
        assert!(near(path(editor, &id)[1], end));
    };
    kept(&editor);

    pull(&mut editor, [-1., -1.], [-50., 0.], NONE);
    assert_eq!(bound(&editor, &id, "startBinding"), None);
    kept(&editor);

    // Para dentro da forma que a outra ponta já segura, não prende.
    pull(&mut editor, [-1., -1.], [200., 0.], NONE);
    assert_eq!(bound(&editor, &id, "startBinding"), None);
    assert_eq!(bound(&editor, &id, "endBinding"), Some("b"));
    editor.run(Command::Undo);

    let from = grip(&editor, side);
    down(&mut editor, from, NONE, 1);
    to(&mut editor, [from[0] - 47., from[1]], NONE);
    assert!(editor.tie_hint().is_some());
    let changes = up(&mut editor);
    let place = editor.scene().elements.len() - 1;
    assert!(changes.reshaped.contains(&place) && changes.elements.contains(&place));
    assert_eq!(bound(&editor, &id, "startBinding"), Some("a"));
    assert_eq!(listed(&editor, "a"), std::slice::from_ref(&id));
    touches(&editor, "a", path(&editor, &id)[0]);
    kept(&editor);

    // Com Ctrl, a ponta se solta e não volta a prender.
    for by in [50., -50.] {
        let from = grip(&editor, side);
        down(&mut editor, from, CTRL, 1);
        to(&mut editor, [from[0] + by, from[1]], CTRL);
        assert!(editor.tie_hint().is_none());
        editor.pointer(Event::Up, CTRL);
        assert_eq!(bound(&editor, &id, "startBinding"), None);
        assert!(listed(&editor, "a").is_empty());
        kept(&editor);
    }
}

#[test]
fn duplicating_shapes_and_arrow_binds_the_copies() {
    let mut editor = two();
    draw(&mut editor, [50., 50.], [350., 50.], NONE);
    editor.pointer(Event::Cancel, NONE);
    down(&mut editor, [-20., -20.], NONE, 1);
    to(&mut editor, [450., 150.], NONE);
    up(&mut editor);
    editor.run(Command::Duplicate);
    let elements = &editor.scene().elements;
    let [a, b, copy] = [&elements[3], &elements[4], &elements[5]].map(|one| one.id.clone());
    assert_eq!(bound(&editor, &copy, "startBinding"), Some(a.as_str()));
    assert_eq!(bound(&editor, &copy, "endBinding"), Some(b.as_str()));
    assert_eq!(listed(&editor, &a), std::slice::from_ref(&copy));
}

#[test]
fn an_elbow_arrow_keeps_its_straight_runs() {
    let end = json!({ "elementId": "b", "fixedPoint": [0.5, -0.05], "mode": "orbit" });
    let elbow = json!({ "elbowed": true, "endBinding": end });
    let start = json!({ "elementId": "b", "fixedPoint": [-0.05, 0.5], "mode": "orbit" });
    let flat = json!({ "elbowed": true, "endBinding": start });
    let mut editor = editor(json!([
        rect("b", [300., 200., 100., 100.], json!({})),
        arrow(
            "canto",
            [0., 0.],
            json!([[0, 0], [350, 0], [350, 195]]),
            elbow
        ),
        arrow("reta", [0., 250.], json!([[0, 0], [295, 0]]), flat),
    ]));
    drag(&mut editor, [380., 280.], [420., 320.], NONE);
    assert_eq!(path(&editor, "canto"), [[0., 0.], [390., 0.], [390., 235.]]);
    // A de um trecho só ganha dois cantos.
    assert_eq!(
        path(&editor, "reta"),
        [[0., 250.], [167.5, 250.], [167.5, 290.], [335., 290.]]
    );
}

#[test]
fn a_binding_to_a_missing_element_is_ignored_and_kept() {
    let ghost = json!({ "elementId": "nada", "focus": 0.2, "gap": 4 });
    let more = json!({ "startBinding": ghost, "endBinding": ghost });
    let elements = json!([
        shape("a", "rectangle", 300., 0.),
        arrow("s", [0., 0.], json!([[0, 0], [100, 0]]), more),
    ]);
    let mut editor = editor(elements.clone());
    let original = text(elements);
    let stamp = Stamp {
        updated: 1,
        nonce: 1,
    };
    assert_eq!(editor.scene().write(&original, stamp).unwrap(), original);
    for at in [[380., 20.], [50., 0.]] {
        click(&mut editor, at, NONE);
        editor.pointer(Event::Nudge { by: [0., 1.] }, NONE);
    }
    assert_eq!(element(&editor, "s").raw["startBinding"], ghost);
    assert_eq!(element(&editor, "s").raw["endBinding"], ghost);
    assert_eq!(element(&editor, "s").y, 1.);
}

#[test]
fn an_old_binding_is_rewritten_only_when_its_tip_moves() {
    let old = json!({ "elementId": "a", "focus": 0, "gap": 4 });
    let inside = json!({ "elementId": "b", "fixedPoint": [0.25, 0.5], "mode": "inside" });
    let more = json!({ "startBinding": old });
    let mut editor = editor(json!([
        shape("a", "rectangle", 0., 0.),
        rect("b", [300., 300., 100., 100.], json!({})),
        arrow("s", [104., 50.], json!([[0, 0], [50, 0], [100, 0]]), more),
        arrow(
            "i",
            [500., 350.],
            json!([[0, 0], [-175, 0]]),
            json!({ "endBinding": inside })
        ),
    ]));
    drag(&mut editor, [380., 380.], [390., 380.], NONE);
    assert_eq!(element(&editor, "s").raw["startBinding"], old);
    assert_eq!(path(&editor, "i")[1], [335., 350.]);
    assert_eq!(element(&editor, "i").raw["endBinding"], inside);

    editor.pointer(Event::Cancel, NONE);
    drag(&mut editor, [50., 80.], [50., 180.], NONE);
    let binding = &element(&editor, "s").raw["startBinding"];
    assert_eq!(binding["mode"], "orbit");
    assert_eq!(binding["fixedPoint"], json!([1., 0.5]));
    touches(&editor, "a", path(&editor, "s")[0]);
}

#[test]
fn the_text_of_an_arrow_goes_to_the_middle_of_the_new_path() {
    let end = json!({ "elementId": "a", "fixedPoint": [0.5, 0.5], "mode": "orbit" });
    let label = json!({
        "id": "t", "type": "text", "x": 90, "y": -12, "width": 20, "height": 25,
        "text": "oi", "originalText": "oi", "containerId": "s",
    });
    let mut editor = editor(json!([
        rect("a", [200., -50., 100., 100.], json!({})),
        arrow(
            "s",
            [0., 0.],
            json!([[0, 0], [195, 0]]),
            json!({ "endBinding": end })
        ),
        label,
    ]));
    let before = element(&editor, "t").clone();
    down(&mut editor, [280., 30.], NONE, 1);
    to(&mut editor, [280., 230.], NONE);
    let tips = path(&editor, "s");
    let text = element(&editor, "t");
    let middle = [text.x + text.width / 2., text.y + text.height / 2.];
    assert!(near(
        middle,
        [
            (tips[0][0] + tips[1][0]) / 2.,
            (tips[0][1] + tips[1][1]) / 2.
        ]
    ));
    to(&mut editor, [280., 30.], NONE);
    up(&mut editor);
    assert_eq!(element(&editor, "t"), &before);
}
