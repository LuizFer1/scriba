use scriba_shell::editor::CodeRenderer;

use super::*;

const NOTE: &str = "antes\n\n```mermaid\ngraph TD\n```\n\ndepois\n\n```rust\nfn x() {}\n```\n";

type Seen = Rc<RefCell<Vec<String>>>;

fn open_with_renderer(
    cx: &mut TestAppContext,
    mode: EditorMode,
) -> (Editor, Seen, &mut VisualTestContext) {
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

/// O que o renderizador que acompanha recebeu: `unit`, `editing` e o corpo.
type Calls = Rc<RefCell<Vec<(usize, bool, String)>>>;

fn open_with_live_renderer(
    cx: &mut TestAppContext,
    mode: EditorMode,
) -> (Editor, Calls, &mut VisualTestContext) {
    let (editor, cx) = open(cx, NOTE);
    let calls = Calls::default();
    let log = calls.clone();
    let renderer: CodeRenderer = Rc::new(move |block, _, _| {
        log.borrow_mut()
            .push((block.unit, block.editing, block.body.clone()));
        div().h(px(80.)).into_any_element()
    });
    editor.update(cx, |editor, cx| {
        editor.set_live_code_renderer("mermaid", renderer);
        editor.set_mode(mode, cx);
    });
    settle(cx);
    (editor, calls, cx)
}

/// A última chamada depois de redesenhar.
fn redrawn(calls: &Calls, cx: &mut VisualTestContext) -> Option<(usize, bool, String)> {
    calls.borrow_mut().clear();
    cx.update(|window, _| window.refresh());
    settle(cx);
    calls.borrow().last().cloned()
}

#[gpui_kit::test]
fn a_live_renderer_draws_under_the_revealed_code(cx: &mut TestAppContext) {
    let (editor, calls, cx) = open_with_live_renderer(cx, EditorMode::LivePreview);
    let outside = redrawn(&calls, cx);
    assert!(matches!(outside, Some((_, false, _))), "{outside:?}");

    place(&editor, cx, "graph");
    let inside = redrawn(&calls, cx);
    assert!(
        matches!(&inside, Some((_, true, body)) if body == "graph TD\n"),
        "{inside:?}"
    );
    assert!(editor.read_with(cx, |e, _| {
        e.displayed_texts().join("|").contains("graph TD")
    }));
}

#[gpui_kit::test]
fn the_unit_stays_while_typing_a_new_line_in_the_block(cx: &mut TestAppContext) {
    let (editor, calls, cx) = open_with_live_renderer(cx, EditorMode::LivePreview);
    place(&editor, cx, "graph");
    keys(cx, "end");
    let before = redrawn(&calls, cx).map(|(unit, ..)| unit);
    keys(cx, "enter");
    type_text(cx, "A-->B");
    let after = redrawn(&calls, cx);
    assert_eq!(after.as_ref().map(|(unit, ..)| *unit), before);
    assert!(
        matches!(&after, Some((_, true, body)) if body == "graph TD\nA-->B\n"),
        "{after:?}"
    );
}

#[gpui_kit::test]
fn a_live_renderer_is_not_called_in_source(cx: &mut TestAppContext) {
    let (editor, calls, cx) = open_with_live_renderer(cx, EditorMode::Source);
    place(&editor, cx, "graph");
    assert_eq!(redrawn(&calls, cx), None);
}

/// Onde o cursor para descendo do começo até passar o bloco e subindo de volta.
fn arrow_path(editor: &Editor, cx: &mut VisualTestContext) -> Vec<usize> {
    set_cursor(editor, cx, 0);
    let downs = std::iter::repeat_n("down", 7);
    let ups = std::iter::repeat_n("up", 7);
    downs
        .chain(ups)
        .map(|key| {
            keys(cx, key);
            cursor(editor, cx)
        })
        .collect()
}

#[gpui_kit::test]
fn arrows_cross_a_live_block_as_before(cx: &mut TestAppContext) {
    let (editor, _calls, cx) = open_with_live_renderer(cx, EditorMode::LivePreview);
    let live = arrow_path(&editor, cx);
    let renderer: CodeRenderer = Rc::new(|_, _, _| div().into_any_element());
    editor.update(cx, |editor, _| {
        editor.set_code_renderer("mermaid", renderer)
    });
    settle(cx);
    assert_eq!(live, arrow_path(&editor, cx));
    assert!(live.contains(&NOTE.find("depois").unwrap_or(0)), "{live:?}");
}

/// [`NOTE`] e um texto longo, com o desenho do bloco mais alto que a janela.
fn open_tall(cx: &mut TestAppContext) -> (Editor, String, &mut VisualTestContext) {
    let (editor, _calls, cx) = open_with_live_renderer(cx, EditorMode::LivePreview);
    let note = format!("{NOTE}\n{}", long_note(200));
    let renderer: CodeRenderer = Rc::new(|_, _, _| div().h(px(2000.)).into_any_element());
    editor.update(cx, |editor, cx| {
        editor.set_text(note.clone(), cx);
        editor.set_live_code_renderer("mermaid", renderer);
    });
    (editor, note, cx)
}

#[gpui_kit::test]
fn page_down_leaves_a_tall_drawing_for_the_text_below(cx: &mut TestAppContext) {
    let (editor, note, cx) = open_tall(cx);
    let code = note.find("graph").unwrap_or(0);
    let below = note.find("```\n\ndepois").map_or(0, |at| at + 4);
    let after = note.find("depois").unwrap_or(0);
    for (start, key) in [
        (code, "pagedown"),
        (0, "pagedown"),
        (code, "shift-pagedown"),
    ] {
        set_cursor(&editor, cx, start);
        let path: Vec<usize> = (0..3)
            .map(|_| {
                keys(cx, key);
                cursor(&editor, cx)
            })
            .collect();
        assert!(path.is_sorted(), "{key} de {start}: {path:?}");
        assert!(
            path.iter().any(|at| (below..=after).contains(at)),
            "{key} de {start} não passa pelo texto logo abaixo: {path:?}"
        );
        assert!(
            path.iter().all(|at| *at < note.len() / 2),
            "{key} de {start} salta para o fim: {path:?}"
        );
    }
}

#[gpui_kit::test]
fn page_up_from_inside_a_tall_drawing_stays_in_the_block(cx: &mut TestAppContext) {
    let (editor, note, cx) = open_tall(cx);
    let fence_end = note.find("```\n\ndepois").map_or(0, |at| at + 3);
    set_cursor(&editor, cx, fence_end);
    // A roda leva a janela até o meio do desenho, sem mexer no cursor.
    let at = position(&editor, cx, fence_end);
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(-1800.))),
        ..Default::default()
    });
    settle(cx);
    keys(cx, "pageup");
    assert_eq!(cursor(&editor, cx), fence_end);
}
