use super::*;
use scriba_shell::editor::{CompletionItem, EditorOptions};

fn item(label: &str, insert: &str, key: Option<&str>) -> CompletionItem {
    CompletionItem {
        label: label.to_owned().into(),
        detail: None,
        insert: insert.to_owned(),
        key: key.map(|key| key.to_owned().into()),
    }
}

fn open_with_provider<'a>(
    cx: &'a mut TestAppContext,
    text: &str,
) -> (Editor, &'a mut VisualTestContext) {
    let (editor, cx) = open(cx, text);
    editor.update(cx, |editor, cx| {
        // Estes testes digitam texto puro; o fechamento tem testes em pairs.rs.
        let options = EditorOptions {
            auto_pair: false,
            ..EditorOptions::default()
        };
        editor.set_options(options, cx);
        editor.set_completion_provider(|_, _| {
            vec![
                item("Projeto", "[[Projeto]]", None),
                item("Atlas", "[[Atlas]]", Some("atlas")),
            ]
        });
    });
    (editor, cx)
}

fn items(editor: &Editor, cx: &mut VisualTestContext) -> Vec<String> {
    editor.read_with(cx, |editor, _| {
        editor
            .completion_items()
            .iter()
            .map(|l| l.to_string())
            .collect()
    })
}

#[gpui_kit::test]
fn typing_opens_the_list(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "");
    type_text(cx, "[[pro");
    assert_eq!(items(&editor, cx), ["Projeto", "Atlas"]);
    assert_eq!(
        editor.read_with(cx, |e, _| e.completion_selected()),
        Some(0)
    );
}

#[gpui_kit::test]
fn down_and_enter_insert_the_second_item(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "");
    let events = events(&editor, cx);
    type_text(cx, "[[pro");
    keys(cx, "down");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), "[[Atlas]]");
    assert_eq!(cursor(&editor, cx), 9);
    assert!(items(&editor, cx).is_empty());
    let accepted = MarkdownEditorEvent::CompletionAccepted {
        key: "atlas".into(),
    };
    assert!(events.borrow().contains(&accepted));
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "[[pro");
}

#[gpui_kit::test]
fn tab_accepts(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "");
    type_text(cx, "[[pro");
    keys(cx, "tab");
    assert_eq!(text(&editor, cx), "[[Projeto]]");
}

#[gpui_kit::test]
fn escape_closes_and_keeps_text(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "");
    type_text(cx, "[[pro");
    keys(cx, "escape");
    assert!(items(&editor, cx).is_empty());
    assert_eq!(text(&editor, cx), "[[pro");
    type_text(cx, "j");
    assert!(items(&editor, cx).is_empty());
}

#[gpui_kit::test]
fn deleting_the_brackets_closes(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "");
    type_text(cx, "[[");
    assert!(!items(&editor, cx).is_empty());
    keys(cx, "backspace");
    assert!(items(&editor, cx).is_empty());
}

#[gpui_kit::test]
fn fast_typing_loses_nothing(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "");
    type_text(cx, "[[projeto atlas");
    assert!(!items(&editor, cx).is_empty());
    assert_eq!(text(&editor, cx), "[[projeto atlas");
}

#[gpui_kit::test]
fn does_not_open_in_reading_or_code(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "```\n\n```\n");
    set_cursor(&editor, cx, 4);
    type_text(cx, "[[a");
    assert!(items(&editor, cx).is_empty());
    let (editor, cx) = open_with_provider(cx, "");
    editor.update(cx, |e, cx| e.set_mode(EditorMode::Reading, cx));
    type_text(cx, "[[a");
    assert!(items(&editor, cx).is_empty());
}

#[gpui_kit::test]
fn enter_continues_lists_when_closed(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "- a");
    keys(cx, "ctrl-end");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), "- a\n- ");
}

#[gpui_kit::test]
fn up_goes_back(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "");
    type_text(cx, "[[pro");
    keys(cx, "down");
    keys(cx, "up");
    assert_eq!(
        editor.read_with(cx, |e, _| e.completion_selected()),
        Some(0)
    );
}

#[gpui_kit::test]
fn moving_the_cursor_closes(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "");
    type_text(cx, "[[pro");
    keys(cx, "left");
    assert!(items(&editor, cx).is_empty());
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), "[[pr\no");
}

#[gpui_kit::test]
fn empty_provider_never_opens(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    editor.update(cx, |e, cx| {
        e.set_options(
            EditorOptions {
                auto_pair: false,
                ..EditorOptions::default()
            },
            cx,
        );
        e.set_completion_provider(|_, _| Vec::new());
    });
    type_text(cx, "[[x");
    assert!(items(&editor, cx).is_empty());
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), "[[x\n");
}

fn many(count: usize) -> Vec<CompletionItem> {
    (0..count)
        .map(|n| item(&format!("Nota {n}"), &format!("[[Nota {n}]]"), None))
        .collect()
}

#[gpui_kit::test]
fn the_list_is_drawn_and_clicking_accepts(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "\nlinha um\nlinha dois\n\n[[Outra]]");
    let events = events(&editor, cx);
    place(&editor, cx, "\nlinha um");
    assert!(cx.debug_bounds("completion-list").is_none());
    type_text(cx, "[[pro");
    assert!(cx.debug_bounds("completion-list").is_some());
    let second = cx.debug_bounds("completion-row-1").expect("segunda linha");
    click(cx, second.center());
    assert!(text(&editor, cx).starts_with("[[Atlas]]\nlinha um"));
    assert_eq!(cursor(&editor, cx), "[[Atlas]]".len());
    assert!(
        events
            .borrow()
            .iter()
            .all(|e| !matches!(e, MarkdownEditorEvent::WikiLinkClicked(_)))
    );
    assert!(cx.debug_bounds("completion-list").is_none());
}

#[gpui_kit::test]
fn down_keeps_the_selected_row_in_view(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    editor.update(cx, |e, _| e.set_completion_provider(|_, _| many(20)));
    type_text(cx, "[[n");
    for _ in 0..19 {
        keys(cx, "down");
    }
    let top = editor.read_with(cx, |e, _| e.completion_top());
    assert!(top >= 12, "topo da rolagem em {top}");
    assert!(cx.debug_bounds("completion-row-19").is_some());
}

#[gpui_kit::test]
fn a_new_list_starts_at_the_top(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    editor.update(cx, |e, _| e.set_completion_provider(|_, _| many(20)));
    type_text(cx, "[[n");
    for _ in 0..19 {
        keys(cx, "down");
    }
    keys(cx, "escape");
    type_text(cx, "[[");
    assert_eq!(editor.read_with(cx, |e, _| e.completion_top()), 0);
}

#[gpui_kit::test]
fn the_list_follows_the_cursor_while_typing(cx: &mut TestAppContext) {
    let (editor, cx) = open_with_provider(cx, "\nlinha um");
    place(&editor, cx, "\nlinha um");
    type_text(cx, "[[p");
    type_text(cx, "ro");
    let list = cx.debug_bounds("completion-list").expect("lista");
    let head = editor.read_with(cx, |e, _| e.selection().end);
    let cursor = editor
        .read_with(cx, |e, _| e.bounds_for_offset(head))
        .expect("cursor");
    assert_eq!(list.left(), cursor.left());
}
