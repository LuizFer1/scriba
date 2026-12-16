use scriba_app::editor::CodeRenderer;

use super::*;

const NOTE: &str = "antes\n\n```mermaid\ngraph TD\n```\n\ndepois\n\n```rust\nfn x() {}\n```\n";

type Seen = Rc<RefCell<Vec<String>>>;

fn open_with_renderer<'a>(
    cx: &'a mut TestAppContext,
    mode: EditorMode,
) -> (Editor, Seen, &'a mut VisualTestContext) {
    let (editor, cx) = open(cx, NOTE);
    let seen = Seen::default();
    let log = seen.clone();
    let renderer: CodeRenderer = Rc::new(move |block, _, _| {
        log.borrow_mut().push(block.body.clone());
        div().into_any_element()
    });
    editor.update(cx, |editor, cx| {
        editor.set_code_renderer("mermaid", renderer);
        editor.set_mode(mode, cx);
    });
    settle(cx);
    (editor, seen, cx)
}

#[gpui_kit::test]
fn renders_with_the_cursor_outside_and_in_reading(cx: &mut TestAppContext) {
    for mode in [EditorMode::LivePreview, EditorMode::Reading] {
        let (editor, seen, cx) = open_with_renderer(cx, mode);
        assert_eq!(
            seen.borrow().first().map(String::as_str),
            Some("graph TD\n")
        );
        assert_eq!(text(&editor, cx), NOTE);
    }
}

#[gpui_kit::test]
fn is_not_called_with_the_cursor_inside_or_in_source(cx: &mut TestAppContext) {
    let (editor, seen, cx) = open_with_renderer(cx, EditorMode::LivePreview);
    seen.borrow_mut().clear();
    place(&editor, cx, "graph");
    settle(cx);
    assert!(seen.borrow().is_empty());
    assert!(editor.read_with(cx, |e, _| {
        e.displayed_texts().join("|").contains("graph TD")
    }));

    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    place(&editor, cx, "antes");
    settle(cx);
    assert!(seen.borrow().is_empty());
}

#[gpui_kit::test]
fn arrow_down_enters_the_block_and_reveals_the_code(cx: &mut TestAppContext) {
    let (editor, seen, cx) = open_with_renderer(cx, EditorMode::LivePreview);
    set_cursor(&editor, cx, 0);
    keys(cx, "down");
    keys(cx, "down");
    let fence = NOTE.find("```mermaid").unwrap_or(0);
    let end = NOTE.find("depois").unwrap_or(0);
    let at = cursor(&editor, cx);
    assert!((fence..end).contains(&at), "cursor em {at}");
    seen.borrow_mut().clear();
    settle(cx);
    assert!(editor.read_with(cx, |e, _| {
        e.displayed_texts().join("|").contains("graph TD")
    }));
    assert!(seen.borrow().is_empty());
}

#[gpui_kit::test]
fn unregistered_language_draws_text(cx: &mut TestAppContext) {
    let (editor, _seen, cx) = open_with_renderer(cx, EditorMode::LivePreview);
    assert!(editor.read_with(cx, |e, _| {
        e.displayed_texts().join("|").contains("fn x() {}")
    }));
}
