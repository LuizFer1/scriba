//! As ferramentas: o que cada uma grava, a linha ponto a ponto e a borracha.

use std::collections::BTreeSet;

use perfect_freehand::{InputPoint, StrokeOptions, get_stroke_points};

use super::super::Tool;
use super::super::outline::outline;
use super::*;
use crate::paint::{points, segment_distance_sq};

const SITE: &str = include_str!("../../../tests/files/real-site.excalidraw");
const STAMP: Stamp = Stamp {
    updated: 1_795_000_000_000,
    nonce: 7,
};

fn tooled(tool: Tool, elements: Value) -> Editor {
    let mut editor = editor(elements);
    editor.stamp(STAMP);
    editor.choose(tool);
    editor
}

/// Os elementos como vão para o arquivo.
fn written(editor: &Editor) -> Vec<Value> {
    let original = text(json!([]));
    let out = editor.scene().write(&original, STAMP).unwrap();
    let doc: Value = serde_json::from_str(&out).unwrap();
    doc["elements"].as_array().unwrap().clone()
}

/// Os campos de um elemento de `kind` gravado pelo excalidraw.com.
pub(super) fn fields(kind: &str) -> BTreeSet<String> {
    let doc: Value = serde_json::from_str(SITE).unwrap();
    let elements = doc["elements"].as_array().unwrap();
    // O arquivo não tem linha: ela é a seta sem as ligações de cotovelo.
    let like = if kind == "line" { "arrow" } else { kind };
    let found = elements.iter().find(|one| one["type"] == like).unwrap();
    let mut keys: BTreeSet<String> = found.as_object().unwrap().keys().cloned().collect();
    if kind == "line" {
        keys.remove("elbowed");
        keys.insert("polygon".to_owned());
    }
    keys
}

fn enter(editor: &mut Editor) -> Changes {
    editor.pointer(Event::Finish, NONE)
}

#[test]
fn every_tool_writes_an_element_with_the_fields_of_excalidraw() {
    for (tool, kind) in [
        (Tool::Rectangle, "rectangle"),
        (Tool::Diamond, "diamond"),
        (Tool::Ellipse, "ellipse"),
        (Tool::Arrow, "arrow"),
        (Tool::Line, "line"),
        (Tool::Freedraw, "freedraw"),
    ] {
        let mut editor = tooled(tool, json!([]));
        let changes = drag(&mut editor, [10., 20.], [110., 70.], NONE);
        assert!(changes.done, "{kind}");
        assert_eq!(editor.tool(), Tool::Select, "{kind}");
        assert_eq!(editor.selected().count(), 1, "{kind}");
        let elements = written(&editor);
        let element = elements[0].as_object().unwrap();
        let keys: BTreeSet<String> = element.keys().cloned().collect();
        let missing: Vec<_> = fields(kind).difference(&keys).cloned().collect();
        assert!(missing.is_empty(), "{kind}: {missing:?}");
        assert_eq!(element["type"], kind);
        assert_eq!(element["id"].as_str().unwrap().len(), 21);
        let size = [&element["width"], &element["height"]];
        assert_eq!(size, [&json!(100), &json!(50)], "{kind}");
    }
}

#[test]
fn a_click_makes_no_shape_and_the_lock_keeps_the_tool() {
    for tool in [Tool::Rectangle, Tool::Ellipse, Tool::Freedraw] {
        let mut editor = tooled(tool, json!([]));
        click(&mut editor, [10., 10.], NONE);
        assert!(editor.scene().elements.is_empty());
        assert_eq!(editor.tool(), tool);
    }
    let mut editor = tooled(Tool::Rectangle, json!([]));
    editor.keep_tool();
    drag(&mut editor, [0., 0.], [40., 40.], NONE);
    drag(&mut editor, [50., 0.], [90., 40.], NONE);
    assert_eq!(editor.tool(), Tool::Rectangle);
    assert_eq!(editor.selected().count(), 0);
    let ids: BTreeSet<&str> = editor.scene().elements.iter().map(|e| &*e.id).collect();
    assert_eq!(ids.len(), 2);
}

#[test]
fn shift_makes_a_square_and_turns_a_line_in_steps() {
    let mut square = tooled(Tool::Rectangle, json!([]));
    drag(&mut square, [100., 100.], [40., 130.], SHIFT);
    assert_eq!(bounds(&square.scene().elements[0]), [40., 100., 60., 60.]);

    let mut line = tooled(Tool::Line, json!([]));
    drag(&mut line, [0., 0.], [100., 4.], SHIFT);
    let element = &line.scene().elements[0];
    assert_eq!(element.height, 0.);
    assert!((element.width - 100_f64.hypot(4.)).abs() < 1e-9);
}

#[test]
fn a_line_point_by_point_ends_with_enter_or_a_double_click() {
    for double in [false, true] {
        let mut editor = tooled(Tool::Arrow, json!([]));
        click(&mut editor, [0., 0.], NONE);
        assert!(editor.by_points());
        to(&mut editor, [50., 0.], NONE);
        click(&mut editor, [50., 0.], NONE);
        to(&mut editor, [50., 40.], NONE);
        let changes = if double {
            click(&mut editor, [50., 40.], NONE);
            down(&mut editor, [50., 40.], NONE, 2);
            assert!(!editor.by_points());
            up(&mut editor)
        } else {
            click(&mut editor, [50., 40.], NONE);
            enter(&mut editor)
        };
        assert_eq!(changes.done, !double);
        assert!(!editor.by_points());
        let elements = written(&editor);
        assert_eq!(elements[0]["points"], json!([[0, 0], [50, 0], [50, 40]]));
    }
}

#[test]
fn escape_drops_what_is_being_made_and_then_the_tool() {
    let mut editor = tooled(Tool::Line, json!([]));
    click(&mut editor, [0., 0.], NONE);
    to(&mut editor, [50., 0.], NONE);
    editor.pointer(Event::Cancel, NONE);
    assert!(editor.scene().elements.is_empty() && !editor.busy());
    editor.pointer(Event::Cancel, NONE);
    assert_eq!(editor.tool(), Tool::Select);
}

#[test]
fn the_eraser_takes_what_it_touches_with_its_text_and_group() {
    let elements = json!([
        rect("a", [0., 0., 40., 40.], json!({})),
        { "id": "t", "type": "text", "x": 5, "y": 5, "width": 10, "height": 10, "containerId": "a" },
        rect("b", [100., 0., 40., 40.], json!({ "groupIds": ["g"] })),
        rect("c", [100., 100., 40., 40.], json!({ "groupIds": ["g"] })),
        rect("d", [200., 0., 40., 40.], json!({ "locked": true })),
        rect("e", [300., 0., 40., 40.], json!({})),
    ]);
    let mut editor = tooled(Tool::Eraser, elements);
    let doomed = |editor: &Editor| -> Vec<String> { editor.doomed().map(str::to_owned).collect() };
    down(&mut editor, [-20., 20.], NONE, 1);
    // Um salto do ponteiro não passa por cima de ninguém.
    to(&mut editor, [320., 20.], NONE);
    assert_eq!(doomed(&editor), ["a", "t", "b", "c", "e"]);
    to(&mut editor, [280., 20.], ALT);
    assert_eq!(doomed(&editor), ["a", "t", "b", "c"]);
    assert!(editor.scene().elements.iter().all(|one| !one.is_deleted));

    assert!(up(&mut editor).done);
    let gone: Vec<bool> = editor
        .scene()
        .elements
        .iter()
        .map(|e| e.is_deleted)
        .collect();
    assert_eq!(gone, [true, true, true, true, false, false]);
    assert_eq!(editor.tool(), Tool::Eraser);
}

#[test]
fn the_eraser_takes_a_curve_where_it_leaves_its_points() {
    let line = json!([{
        "id": "l", "type": "line", "x": 0, "y": 0, "roundness": { "type": 2 },
        "points": [[0, 0], [400, 0], [400, 400]],
    }]);
    let mut editor = tooled(Tool::Eraser, line);
    let curve = outline(&editor.scene().elements[0]);
    let highest = curve
        .into_iter()
        .min_by(|a, b| a[1].total_cmp(&b[1]))
        .unwrap();
    assert!(highest[1] < -20., "{highest:?}");
    down(&mut editor, highest, NONE, 1);
    assert_eq!(editor.doomed().count(), 1);
}

/// A linha central que o desenho faz de um traço (o `streamline` padrão).
fn drawn(element: &Element) -> Vec<Point> {
    let input: Vec<InputPoint> = points(element)
        .into_iter()
        .map(|point| InputPoint::Array(point, None))
        .collect();
    let options = StrokeOptions {
        size: Some(8.5),
        streamline: Some(0.5),
        last: Some(true),
        ..Default::default()
    };
    let line = get_stroke_points(&input, &options);
    line.into_iter().map(|one| one.point).collect()
}

/// O quanto o ponto de `a` mais afastado de `b` está dela.
fn away(a: &[Point], b: &[Point]) -> f64 {
    let near = |&point: &Point| {
        let pairs = b.iter().zip(b.iter().skip(1));
        let all = pairs.map(|(&from, &to)| segment_distance_sq(point, from, to));
        all.fold(f64::MAX, f64::min).sqrt()
    };
    a.iter().map(near).fold(0., f64::max)
}

#[test]
fn releasing_a_freehand_stroke_drops_points_and_keeps_its_shape() {
    // Um ponto a cada pixel de tela.
    let step = 1. / CAMERA.zoom;
    let corner = |ix: u32| {
        let run = f64::from(ix) * step;
        [run.min(100.), (run - 100.).max(0.)]
    };
    let curve = |ix: u32| {
        let turn = f64::from(ix) * step / 80.;
        [80. * turn.sin(), 80. * (1. - turn.cos())]
    };
    for path in [&corner as &dyn Fn(u32) -> Point, &curve] {
        let mut editor = tooled(Tool::Freedraw, json!([]));
        down(&mut editor, path(0), NONE, 1);
        for ix in 1..=400 {
            to(&mut editor, path(ix), NONE);
        }
        let before = editor.scene().elements[0].clone();
        up(&mut editor);
        let after = &editor.scene().elements[0];
        let (all, kept) = (points(&before).len(), points(after).len());
        assert!(kept * 3 < all * 2, "{kept} de {all}");
        let (was, is) = (drawn(&before), drawn(after));
        let off = away(&was, &is).max(away(&is, &was));
        assert!(off < 2., "{off}");
    }
}

#[test]
fn escape_in_the_middle_of_erasing_keeps_everything() {
    let mut editor = tooled(
        Tool::Eraser,
        json!([rect("a", [0., 0., 40., 40.], json!({}))]),
    );
    down(&mut editor, [20., 20.], NONE, 1);
    assert_eq!(editor.doomed().count(), 1);
    let changes = editor.pointer(Event::Cancel, NONE);
    assert_eq!((changes.elements, changes.done), (vec![0], false));
    assert_eq!(editor.doomed().count(), 0);
    up(&mut editor);
    assert!(!editor.scene().elements[0].is_deleted);
}
