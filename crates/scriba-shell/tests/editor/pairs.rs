use super::*;
use scriba_shell::editor::{CompletionItem, EditorOptions};

#[gpui_kit::test]
fn typing_a_bracket_inserts_the_pair_and_the_closer_skips_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    type_text(cx, "(a)");
    assert_eq!(text(&editor, cx), "(a)");
    assert_eq!(cursor(&editor, cx), 3);
    type_text(cx, "(");
    assert_eq!(text(&editor, cx), "(a)()");
    assert_eq!(cursor(&editor, cx), 4);
}

#[gpui_kit::test]
fn a_selection_is_wrapped(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um dois");
    editor.update(cx, |editor, cx| editor.select(3..7, cx));
    type_text(cx, "(");
    assert_eq!(text(&editor, cx), "um (dois)");
    assert_eq!(selected(&editor, cx), "dois");
}

#[gpui_kit::test]
fn backspace_in_an_empty_pair_removes_both(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    type_text(cx, "a(");
    assert_eq!(text(&editor, cx), "a()");
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), "a");
}

#[gpui_kit::test]
fn no_pairs_inside_code(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "```\nx\n```\n\n`ab`\n");
    place(&editor, cx, "x");
    type_text(cx, "(");
    place(&editor, cx, "b`");
    type_text(cx, "[");
    assert_eq!(text(&editor, cx), "```\n(x\n```\n\n`a[b`\n");
}

#[gpui_kit::test]
fn an_apostrophe_inside_a_word_is_just_an_apostrophe(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    type_text(cx, "don't");
    assert_eq!(text(&editor, cx), "don't");
}

#[gpui_kit::test]
fn a_dead_key_composition_is_not_paired(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "\"", Some(1..1), window, cx);
            editor.replace_text_in_range(None, "\"", window, cx);
        });
    });
    settle(cx);
    assert_eq!(text(&editor, cx), "\"");
}

#[gpui_kit::test]
fn turned_off_it_types_plain_text(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    editor.update(cx, |editor, cx| {
        let options = EditorOptions {
            auto_pair: false,
            ..EditorOptions::default()
        };
        editor.set_options(options, cx);
    });
    type_text(cx, "([");
    assert_eq!(text(&editor, cx), "([");
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), "(");
}

#[gpui_kit::test]
fn brackets_and_completion_make_one_link(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    editor.update(cx, |editor, _| {
        editor.set_completion_provider(|_, _| {
            vec![CompletionItem {
                label: "Projeto".into(),
                detail: None,
                insert: "[[Projeto]]".to_owned(),
                key: None,
            }]
        });
    });
    type_text(cx, "[[pro");
    assert_eq!(text(&editor, cx), "[[pro]]");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), "[[Projeto]]");
}

#[gpui_kit::test]
fn a_closing_quote_or_backtick_after_a_word_is_typed_alone(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "\"word");
    editor.update(cx, |editor, cx| editor.select(5..5, cx));
    type_text(cx, "\"");
    assert_eq!(text(&editor, cx), "\"word\"");
    let (editor, cx) = open(cx, "`word");
    editor.update(cx, |editor, cx| editor.select(5..5, cx));
    type_text(cx, "`");
    assert_eq!(text(&editor, cx), "`word`");
}
