//! Apagar a escolha e o que o botão direito escolhe.

use serde_json::json;

use super::*;
use crate::edit::Command;

fn pick(editor: &mut Editor, at: Point) {
    editor.pick(CAMERA.to_scene(screen(at)), CAMERA.zoom);
}

#[test]
fn delete_takes_the_text_of_a_shape_and_undo_brings_both_back() {
    let bound = json!({ "boundElements": [{ "type": "text", "id": "t" }] });
    let mut editor = editor(json!([
        rect("a", [0., 0., 200., 100.], bound),
        { "id": "t", "type": "text", "x": 80, "y": 40, "width": 40, "height": 20,
          "text": "oi", "containerId": "a" },
    ]));
    click(&mut editor, [20., 20.], NONE);
    assert!(editor.run(Command::Delete).done);
    assert!(editor.scene().elements.iter().all(|one| one.is_deleted));
    assert!(chosen(&editor).is_empty());
    editor.run(Command::Undo);
    assert!(editor.scene().elements.iter().all(|one| !one.is_deleted));
}

#[test]
fn delete_does_nothing_with_a_locked_element_chosen() {
    let mut editor = editor(json!([rect("a", [0., 0., 100., 100.], json!({}))]));
    click(&mut editor, [50., 50.], NONE);
    editor.run(Command::Lock);
    assert_eq!(chosen(&editor), ["a"]);
    assert!(!editor.run(Command::Delete).done);
    assert!(!element(&editor, "a").is_deleted);
}

#[test]
fn the_right_button_keeps_a_multiple_choice_and_takes_a_whole_group() {
    let group = json!({ "groupIds": ["g"] });
    let mut editor = editor(json!([
        rect("a", [0., 0., 50., 50.], json!({})),
        rect("b", [100., 0., 50., 50.], json!({})),
        rect("c", [200., 0., 50., 50.], group.clone()),
        rect("d", [300., 0., 50., 50.], group),
    ]));
    click(&mut editor, [25., 25.], NONE);
    click(&mut editor, [125., 25.], SHIFT);
    pick(&mut editor, [25., 25.]);
    assert_eq!(chosen(&editor), ["a", "b"]);
    pick(&mut editor, [225., 25.]);
    assert_eq!(chosen(&editor), ["c", "d"]);
    pick(&mut editor, [600., 600.]);
    assert!(chosen(&editor).is_empty());
}
