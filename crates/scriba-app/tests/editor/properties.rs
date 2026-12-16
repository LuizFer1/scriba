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

const LISTS: &str = "---\ntags:\n  - a\n  - b\naliases: [x]\nprazo: 2026-01-01\n---\n\ncorpo\n";

fn open_lists(cx: &mut TestAppContext) -> (Editor, &mut VisualTestContext) {
    let (editor, cx) = open(cx, LISTS);
    place(&editor, cx, "corpo");
    cx.update(|window, _| window.activate_window());
    settle(cx);
    (editor, cx)
}

#[gpui_kit::test]
fn a_chip_added_and_removed_keeps_the_block_format(cx: &mut TestAppContext) {
    let (editor, cx) = open_lists(cx);
    focus_field(cx, "chip-input-0");
    type_text(cx, "c");
    keys(cx, "enter");
    assert_eq!(
        text(&editor, cx),
        LISTS.replace("  - b\n", "  - b\n  - c\n")
    );
    focus_field(cx, "chip-remove-0-0");
    assert_eq!(
        text(&editor, cx),
        LISTS.replace("  - a\n  - b\n", "  - b\n  - c\n")
    );
}

#[gpui_kit::test]
fn a_comma_closes_a_chip_and_backspace_in_an_empty_field_removes_the_last(cx: &mut TestAppContext) {
    let (editor, cx) = open_lists(cx);
    focus_field(cx, "chip-input-1");
    type_text(cx, "y,");
    assert_eq!(text(&editor, cx), LISTS.replace("[x]", "[x, y]"));
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), LISTS);
    keys(cx, "backspace");
    assert_eq!(
        text(&editor, cx),
        LISTS.replace("aliases: [x]", "aliases: []")
    );
}

#[gpui_kit::test]
fn backspace_with_text_in_the_chip_field_only_edits_the_text(cx: &mut TestAppContext) {
    let (editor, cx) = open_lists(cx);
    focus_field(cx, "chip-input-1");
    type_text(cx, "yz");
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), LISTS);
    keys(cx, "escape");
    assert_eq!(text(&editor, cx), LISTS);
}

#[gpui_kit::test]
fn picking_a_date_writes_it_as_year_month_day(cx: &mut TestAppContext) {
    let (editor, cx) = open_lists(cx);
    focus_field(cx, "property-date-2");
    settle(cx);
    cx.update(|window, cx| window.click("calendar-2026-01-15-0-2", cx));
    settle(cx);
    assert_eq!(text(&editor, cx), LISTS.replace("2026-01-01", "2026-01-15"));
}

#[gpui_kit::test]
fn the_time_field_of_a_date_time_writes_on_enter_and_refuses_nonsense(cx: &mut TestAppContext) {
    let note = "---\ninicio: 2026-03-12T09:00\n---\n\ncorpo\n";
    let (editor, cx) = open(cx, note);
    place(&editor, cx, "corpo");
    cx.update(|window, _| window.activate_window());
    settle(cx);
    focus_field(cx, "property-time-0");
    keys(cx, "ctrl-a");
    type_text(cx, "xx");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), note);
    keys(cx, "ctrl-a");
    type_text(cx, "14:30");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), note.replace("09:00", "14:30"));
}

fn changes_counter(editor: &Editor, cx: &mut VisualTestContext) -> Rc<RefCell<u32>> {
    let changes = Rc::new(RefCell::new(0));
    let counted = changes.clone();
    cx.update(|_, cx| {
        cx.subscribe(editor, move |_, event: &MarkdownEditorEvent, _| {
            if *event == MarkdownEditorEvent::Changed {
                *counted.borrow_mut() += 1;
            }
        })
        .detach();
    });
    changes
}

#[gpui_kit::test]
fn a_value_of_the_wrong_type_is_shown_raw_with_a_notice_and_never_rewritten(
    cx: &mut TestAppContext,
) {
    let note = "---\nprazo: amanhã\n---\n\ncorpo\n";
    let (editor, cx) = open(cx, note);
    editor.update(cx, |e, _| {
        e.set_property_type_provider(|key, _| (key == "prazo").then_some(PropertyType::Date));
    });
    place(&editor, cx, "corpo");
    cx.update(|window, _| window.activate_window());
    let changes = changes_counter(&editor, cx);
    let mut widths = Vec::new();
    for label in [
        "Data inválida",
        &"Este valor não é uma data válida. ".repeat(12),
    ] {
        editor.update(cx, |e, cx| {
            let mut labels = EditorLabels::default();
            labels.invalid[3] = label.to_string().into();
            e.set_labels(labels, cx);
        });
        settle(cx);
        assert!(cx.debug_bounds("property-0-prazo").is_none());
        widths.push(
            cx.debug_bounds("property-notice-0")
                .expect("aviso")
                .size
                .height,
        );
    }
    assert!(widths[0] > px(10.) && widths[1] > widths[0], "{widths:?}");
    let at = cx
        .debug_bounds("property-notice-0")
        .expect("aviso")
        .center();
    click(cx, at);
    place(&editor, cx, "corpo");
    settle(cx);
    assert_eq!(text(&editor, cx), note);
    assert_eq!(*changes.borrow(), 0);
}

#[gpui_kit::test]
fn a_nested_map_is_shown_raw_and_is_not_editable(cx: &mut TestAppContext) {
    let note = "---\nautor:\n  nome: Ana\ntitle: x\n---\n\ncorpo\n";
    let (editor, cx) = open(cx, note);
    place(&editor, cx, "corpo");
    cx.update(|window, _| window.activate_window());
    let changes = changes_counter(&editor, cx);
    settle(cx);
    assert!(cx.debug_bounds("property-notice-0").is_some());
    assert!(cx.debug_bounds("property-0-autor").is_none());
    assert!(cx.debug_bounds("property-1-title").is_some());
    assert_eq!(text(&editor, cx), note);
    assert_eq!(*changes.borrow(), 0);
}

#[gpui_kit::test]
fn up_on_the_first_body_line_focuses_the_last_field_and_tab_walks_the_fields(
    cx: &mut TestAppContext,
) {
    let (editor, cx) = open_fields(cx);
    keys(cx, "up");
    // O foco está no campo de horas: digitar muda só ele.
    keys(cx, "ctrl-a");
    type_text(cx, "7");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), FIELDS.replace("2.5", "7"));
    // Cada linha tem o controle e o botão do menu: quatro paradas até o status.
    keys(cx, "shift-tab shift-tab shift-tab shift-tab");
    keys(cx, "ctrl-a");
    type_text(cx, "feito");
    keys(cx, "enter");
    assert!(
        text(&editor, cx).contains("status: feito"),
        "{:?}",
        text(&editor, cx)
    );
    // Tab avança pelas mesmas quatro paradas, de volta às horas.
    keys(cx, "tab tab tab tab ctrl-a");
    type_text(cx, "9");
    keys(cx, "enter");
    assert!(text(&editor, cx).contains("horas: 9"));
}

#[gpui_kit::test]
fn escape_and_down_on_the_last_field_return_to_the_body_start(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    let body = place(&editor, cx, "corpo");
    editor.update(cx, |e, cx| e.select(body + 3..body + 3, cx));
    keys(cx, "up");
    keys(cx, "escape");
    assert_eq!(cursor(&editor, cx), body);
    keys(cx, "up down");
    assert_eq!(cursor(&editor, cx), body);
    keys(cx, "right");
    assert_eq!(cursor(&editor, cx), body + 1);
}

#[gpui_kit::test]
fn up_without_frontmatter_only_moves_the_cursor(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um\ndois\n");
    place(&editor, cx, "dois");
    keys(cx, "up");
    assert_eq!(cursor(&editor, cx), 0);
    keys(cx, "up");
    assert_eq!(text(&editor, cx), "um\ndois\n");
}

#[gpui_kit::test]
fn up_in_source_mode_moves_into_the_yaml(cx: &mut TestAppContext) {
    let (editor, cx) = open_fields(cx);
    let body = place(&editor, cx, "corpo");
    editor.update(cx, |e, cx| e.set_mode(EditorMode::Source, cx));
    settle(cx);
    keys(cx, "up");
    assert!(cursor(&editor, cx) < body);
    type_text(cx, "x");
    assert!(text(&editor, cx).contains('x'));
}

#[gpui_kit::test]
fn the_menu_opens_by_keyboard_and_tab_from_a_changed_rename_keeps_the_focus(
    cx: &mut TestAppContext,
) {
    let (editor, cx) = open_fields(cx);
    focus_field(cx, "property-0-status");
    // Tab leva ao botão do menu; Enter o abre e Enter escolhe Renomear.
    keys(cx, "tab enter");
    keys(cx, "down enter");
    keys(cx, "ctrl-a");
    type_text(cx, "estado");
    keys(cx, "tab");
    type_text(cx, "x");
    keys(cx, "enter");
    let text = text(&editor, cx);
    assert!(text.contains("estado: abertox"), "{text:?}");
}
