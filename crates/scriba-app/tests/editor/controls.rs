use super::*;

const LIST: &str = "- Fases\n  - um\n  - dois\n\ntexto\n\n```rust\nfn main() {}\n```\n";

fn has(cx: &mut VisualTestContext, selector: String) -> bool {
    cx.debug_bounds(Box::leak(selector.into_boxed_str()))
        .is_some()
}

fn at_end(editor: &Editor, cx: &mut VisualTestContext) {
    let end = text(editor, cx).len();
    set_cursor(editor, cx, end);
}

fn unit_of(editor: &Editor, cx: &mut VisualTestContext, needle: &str) -> usize {
    let text = text(editor, cx);
    let at = text.find(needle).expect("texto");
    scriba_core::preview::unit_at(&scriba_core::preview::units(&text), at)
}

#[gpui_kit::test]
fn the_copy_button_puts_the_block_content_on_the_clipboard(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, LIST);
    let ix = unit_of(&editor, cx, "```rust");
    set_cursor(&editor, cx, 0);
    let bounds = cx
        .debug_bounds(Box::leak(format!("code-copy-{ix}").into_boxed_str()))
        .expect("botão Copiar");
    click(cx, bounds.center());
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("fn main() {}\n"));
}

#[gpui_kit::test]
fn nested_items_have_guides_and_their_parent_does_not(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, LIST);
    at_end(&editor, cx);
    let parent = unit_of(&editor, cx, "- Fases");
    let child = unit_of(&editor, cx, "  - um");
    let second = unit_of(&editor, cx, "  - dois");
    assert!(has(cx, format!("list-guide-{child}")));
    assert!(has(cx, format!("list-guide-{second}")));
    assert!(!has(cx, format!("list-guide-{parent}")));
    assert!(has(cx, format!("item-handle-{child}")));
}

#[gpui_kit::test]
fn the_source_mode_has_no_guides_nor_copy_button(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, LIST);
    let child = unit_of(&editor, cx, "  - um");
    let code = unit_of(&editor, cx, "```rust");
    set_cursor(&editor, cx, 0);
    for selector in ["list-guide", "item-handle"] {
        assert!(has(cx, format!("{selector}-{child}")), "{selector}");
    }
    assert!(has(cx, format!("code-copy-{code}")));
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    settle(cx);
    for selector in ["list-guide", "item-handle", "code-copy"] {
        for ix in [child, code] {
            assert!(!has(cx, format!("{selector}-{ix}")), "{selector}-{ix}");
        }
    }
}

#[gpui_kit::test]
fn the_reading_mode_has_guides_and_the_copy_button_but_no_handle(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, LIST);
    let child = unit_of(&editor, cx, "  - um");
    let code = unit_of(&editor, cx, "```rust");
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert!(has(cx, format!("list-guide-{child}")));
    assert!(has(cx, format!("code-copy-{code}")));
    assert!(!has(cx, format!("item-handle-{child}")));
}

#[gpui_kit::test]
fn the_handle_does_not_cover_the_fold_arrow(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "- a\n  - b\n    - c\n");
    at_end(&editor, cx);
    let ix = unit_of(&editor, cx, "  - b");
    let bounds = |cx: &mut VisualTestContext, name: String| {
        cx.debug_bounds(Box::leak(name.into_boxed_str()))
            .expect("controle")
    };
    let arrow = bounds(cx, format!("fold-{ix}"));
    let handle = bounds(cx, format!("item-handle-{ix}"));
    assert!(!arrow.intersects(&handle), "{arrow:?} {handle:?}");
}

#[gpui_kit::test]
fn dragging_the_handle_moves_the_item_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let source = "- a\n  - x\n- b\n- c\n";
    let (editor, cx) = open(cx, source);
    at_end(&editor, cx);
    let first = unit_of(&editor, cx, "- a");
    let handle = cx
        .debug_bounds(Box::leak(format!("item-handle-{first}").into_boxed_str()))
        .expect("alça");
    let to = position(&editor, cx, source.find("- c").expect("item") + 3);
    cx.simulate_mouse_down(handle.center(), MouseButton::Left, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    settle(cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(text(&editor, cx), "- b\n- a\n  - x\n- c\n");
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), source);
}
