use scriba_core::frontmatter::{PropertyType, Value};

use super::*;

const NOTE: &str =
    "---\r\ntitle: Roteiro # nota\r\ntags: [a, b]\r\nprazo: 2026-01-01\r\n---\r\n\r\ncorpo\r\n";

fn scalar(text: &str) -> Option<Value> {
    Some(Value::Scalar(text.to_owned()))
}

#[gpui_kit::test]
fn set_property_changes_only_the_keys_line_and_undo_restores_the_yaml(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, NOTE);
    editor.update(cx, |e, cx| {
        e.set_property("prazo", scalar("2026-02-02"), cx)
    });
    settle(cx);
    assert_eq!(text(&editor, cx), NOTE.replace("2026-01-01", "2026-02-02"));

    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), NOTE);
}

#[gpui_kit::test]
fn rename_and_remove_edit_the_buffer_and_emit_changed(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, NOTE);
    let changes = Rc::new(RefCell::new(0));
    let counted = changes.clone();
    cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, event: &MarkdownEditorEvent, _| {
            if *event == MarkdownEditorEvent::Changed {
                *counted.borrow_mut() += 1;
            }
        })
        .detach();
    });
    editor.update(cx, |e, cx| e.rename_property("prazo", "limite", cx));
    editor.update(cx, |e, cx| e.rename_property("limite", "title", cx));
    editor.update(cx, |e, cx| e.set_property("tags", None, cx));
    settle(cx);
    assert_eq!(
        text(&editor, cx),
        "---\r\ntitle: Roteiro # nota\r\nlimite: 2026-01-01\r\n---\r\n\r\ncorpo\r\n"
    );
    assert_eq!(*changes.borrow(), 2);
}

#[gpui_kit::test]
fn a_value_the_registered_type_refuses_is_not_written(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, NOTE);
    editor.update(cx, |e, _| {
        e.set_property_type_provider(|key, _| (key == "prazo").then_some(PropertyType::Date));
    });
    editor.update(cx, |e, cx| e.set_property("prazo", scalar("amanhã"), cx));
    assert_eq!(text(&editor, cx), NOTE);
    editor.update(cx, |e, cx| {
        e.set_property("prazo", scalar("2026-03-03"), cx)
    });
    assert!(text(&editor, cx).contains("prazo: 2026-03-03"));
}

#[gpui_kit::test]
fn add_properties_creates_the_block_then_adds_empty_keys(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "corpo\n");
    editor.update(cx, |e, cx| e.add_properties(cx));
    settle(cx);
    assert!(text(&editor, cx).starts_with("---\nproperty:"));
    assert!(text(&editor, cx).ends_with("---\ncorpo\n"));
    assert_eq!(selected(&editor, cx), "property");

    editor.update(cx, |e, cx| e.add_properties(cx));
    assert_eq!(selected(&editor, cx), "property2");
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(text(&editor, cx), "corpo\n");
}

#[gpui_kit::test]
fn the_editor_reports_a_requested_type(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, NOTE);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let kept = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, event: &MarkdownEditorEvent, _| {
            kept.borrow_mut().push(event.clone());
        })
        .detach();
    });
    editor.update(cx, |e, cx| {
        e.set_property_type("prazo", Some(PropertyType::Date), cx)
    });
    assert_eq!(
        *seen.borrow(),
        [MarkdownEditorEvent::PropertyTypeChanged {
            key: "prazo".into(),
            ty: Some(PropertyType::Date)
        }]
    );
    assert_eq!(text(&editor, cx), NOTE);
}

const FIELDS: &str = "---\nstatus: aberto\npublicado: false\nhoras: 2.5\n---\n\ncorpo\n";

fn open_fields<'a>(cx: &'a mut TestAppContext) -> (Editor, &'a mut VisualTestContext) {
    let (editor, cx) = open(cx, FIELDS);
    place(&editor, cx, "corpo");
    cx.update(|window, _| window.activate_window());
    settle(cx);
    (editor, cx)
}

fn focus_field(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect("campo da propriedade");
    click(cx, bounds.center());
}

#[gpui_kit::test]
fn typing_in_a_field_and_confirming_changes_only_that_line(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    focus_field(cx, "property-0-status");
    keys(cx, "ctrl-a");
    type_text(cx, "feito");
    assert_eq!(text(&editor, cx), FIELDS);
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), FIELDS.replace("aberto", "feito"));
}

#[gpui_kit::test]
fn the_number_field_refuses_letters(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    focus_field(cx, "property-2-horas");
    keys(cx, "ctrl-a");
    type_text(cx, "abc");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), FIELDS);
    keys(cx, "ctrl-a");
    type_text(cx, "4");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), FIELDS.replace("2.5", "4"));
}

#[gpui_kit::test]
fn the_checkbox_toggles_false_and_true(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    focus_field(cx, "property-1-publicado");
    settle(cx);
    assert_eq!(text(&editor, cx), FIELDS.replace("false", "true"));
    focus_field(cx, "property-1-publicado");
    settle(cx);
    assert_eq!(text(&editor, cx), FIELDS);
}

#[gpui_kit::test]
fn escape_leaves_the_field_without_writing(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    focus_field(cx, "property-0-status");
    keys(cx, "ctrl-a");
    type_text(cx, "feito");
    keys(cx, "escape");
    assert_eq!(text(&editor, cx), FIELDS);
}

#[gpui_kit::test]
fn reading_has_no_fields_and_source_shows_the_yaml(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    editor.update(cx, |e, cx| e.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert!(cx.debug_bounds("property-0-status").is_none());
    editor.update(cx, |e, cx| e.set_mode(EditorMode::Source, cx));
    settle(cx);
    assert!(cx.debug_bounds("property-0-status").is_none());
    assert!(cx.debug_bounds("properties").is_none());
}

#[gpui_kit::test]
fn leaving_the_field_confirms_the_text(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    focus_field(cx, "property-0-status");
    keys(cx, "ctrl-a");
    type_text(cx, "feito");
    assert_eq!(text(&editor, cx), FIELDS);
    focus_field(cx, "property-2-horas");
    assert_eq!(text(&editor, cx), FIELDS.replace("aberto", "feito"));
}

#[gpui_kit::test]
fn escape_then_leaving_the_field_writes_nothing(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    focus_field(cx, "property-0-status");
    keys(cx, "ctrl-a");
    type_text(cx, "feito");
    keys(cx, "escape");
    focus_field(cx, "property-2-horas");
    settle(cx);
    assert_eq!(text(&editor, cx), FIELDS);
}

#[gpui_kit::test]
fn a_repeated_key_has_no_field_so_no_row_writes_to_the_other(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, "---\nstatus: a\nstatus: b\n---\n\ncorpo\n");
    settle(cx);
    assert!(cx.debug_bounds("property-0-status").is_none());
    assert!(cx.debug_bounds("property-1-status").is_none());
}

#[gpui_kit::test]
fn keys_in_a_field_do_not_reach_the_note(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    focus_field(cx, "property-0-status");
    keys(cx, "tab shift-tab down pagedown shift-enter");
    assert_eq!(text(&editor, cx), FIELDS);
}

#[gpui_kit::test]
fn fields_work_after_reading_goes_back_to_live(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    editor.update(cx, |e, cx| e.set_mode(EditorMode::Reading, cx));
    settle(cx);
    editor.update(cx, |e, cx| e.set_mode(EditorMode::LivePreview, cx));
    settle(cx);
    focus_field(cx, "property-0-status");
    keys(cx, "ctrl-a");
    type_text(cx, "feito");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), FIELDS.replace("aberto", "feito"));
}
