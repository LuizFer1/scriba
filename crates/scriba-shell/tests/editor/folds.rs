use super::*;

const MINUTES: &str =
    "# Ata\n\n## Pauta\n\nponto um\n\n## Decisões\n\nfeito\n\n## Próximos\n\nnada\n";

fn fold(cx: &mut VisualTestContext, ix: usize) {
    let bounds = cx
        .debug_bounds(Box::leak(format!("fold-{ix}").into_boxed_str()))
        .expect("seta de dobra");
    click(cx, bounds.center());
}

fn shown(editor: &Editor, cx: &mut VisualTestContext) -> Vec<String> {
    editor.read_with(cx, |editor, _| editor.displayed_texts())
}

#[gpui_kit::test]
fn folding_the_sections_leaves_only_the_titles(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    for ix in [2, 6, 10] {
        fold(cx, ix);
    }
    let shown = shown(&editor, cx);
    for gone in ["ponto um", "feito", "nada"] {
        assert!(!shown.iter().any(|text| text == gone), "{shown:?}");
    }
    for title in ["Pauta", "Decisões", "Próximos"] {
        assert!(shown.iter().any(|text| text == title), "{shown:?}");
    }
}

#[gpui_kit::test]
fn folding_and_unfolding_keeps_the_text_byte_for_byte(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    fold(cx, 2);
    fold(cx, 2);
    assert_eq!(text(&editor, cx), MINUTES);
    assert!(shown(&editor, cx).iter().any(|text| text == "ponto um"));
}

#[gpui_kit::test]
fn the_source_mode_hides_nothing(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    fold(cx, 2);
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    settle(cx);
    assert!(
        shown(&editor, cx)
            .iter()
            .any(|text| text.contains("ponto um"))
    );
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert!(!shown(&editor, cx).iter().any(|text| text == "ponto um"));
}

#[gpui_kit::test]
fn typing_before_a_fold_keeps_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    fold(cx, 2);
    set_cursor(&editor, cx, 0);
    type_text(cx, "novo ");
    assert!(!shown(&editor, cx).iter().any(|text| text == "ponto um"));
}

#[gpui_kit::test]
fn the_source_mode_has_no_fold_arrow(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    settle(cx);
    assert!(cx.debug_bounds("fold-2").is_none());
}

fn hidden_cursor(editor: &Editor, cx: &mut VisualTestContext) -> bool {
    editor.read_with(cx, |editor, _| editor.cursor_in_fold())
}

#[gpui_kit::test]
fn vertical_moves_skip_the_folded_section(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    fold(cx, 2);
    let pauta = place(&editor, cx, "## Pauta") + 3;
    set_cursor(&editor, cx, pauta);
    keys(cx, "down");
    let decisoes = text(&editor, cx).find("Decisões").unwrap();
    assert_eq!(cursor(&editor, cx), decisoes);
    keys(cx, "up");
    assert_eq!(cursor(&editor, cx), pauta);
    assert!(!hidden_cursor(&editor, cx));
}

#[gpui_kit::test]
fn right_at_the_end_of_a_folded_title_leaves_the_fold(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    fold(cx, 2);
    let end = text(&editor, cx).find("\n\nponto").unwrap();
    set_cursor(&editor, cx, end);
    keys(cx, "right");
    let next = text(&editor, cx).find("Decisões").unwrap();
    assert_eq!(cursor(&editor, cx), next);
    keys(cx, "left left left left");
    assert_eq!(cursor(&editor, cx), end);
}

#[gpui_kit::test]
fn selecting_across_a_fold_copies_the_hidden_text(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    fold(cx, 2);
    place(&editor, cx, "Pauta");
    keys(cx, "shift-down ctrl-c");
    assert!(!hidden_cursor(&editor, cx));
    let clipboard = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(clipboard.as_deref(), Some("Pauta\n\nponto um\n\n## "));
}

#[gpui_kit::test]
fn paging_through_folds_never_stops_inside_one(cx: &mut TestAppContext) {
    let note = (0..30)
        .map(|n| format!("## S{n}\n\ncorpo {n}\n\n"))
        .collect::<String>();
    let (editor, cx) = open(cx, &note);
    for n in 0..30 {
        fold(cx, n * 4);
    }
    for _ in 0..4 {
        keys(cx, "pagedown");
        assert!(!hidden_cursor(&editor, cx));
    }
    for _ in 0..4 {
        keys(cx, "pageup");
        assert!(!hidden_cursor(&editor, cx));
    }
}

#[gpui_kit::test]
fn finding_a_term_inside_a_fold_opens_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    fold(cx, 2);
    assert!(!shown(&editor, cx).iter().any(|text| text == "ponto um"));
    keys(cx, "ctrl-f");
    type_text(cx, "ponto");
    assert!(shown(&editor, cx).iter().any(|text| text == "ponto um"));
    assert_eq!(selected(&editor, cx), "ponto");
    assert!(!hidden_cursor(&editor, cx));
}

#[gpui_kit::test]
fn undo_inside_a_folded_section_opens_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    let at = place(&editor, cx, "ponto um");
    set_cursor(&editor, cx, at);
    type_text(cx, "X");
    fold(cx, 2);
    assert!(hidden_cursor(&editor, cx) || !shown(&editor, cx).iter().any(|t| t.contains("Xponto")));
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), MINUTES);
    assert!(shown(&editor, cx).iter().any(|text| text == "ponto um"));
}

#[gpui_kit::test]
fn going_to_an_offset_inside_a_fold_opens_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, MINUTES);
    fold(cx, 2);
    let at = MINUTES.find("ponto").unwrap_or(0);
    editor.update(cx, |editor, cx| editor.scroll_to_offset(at, cx));
    settle(cx);
    assert!(shown(&editor, cx).iter().any(|text| text == "ponto um"));
    assert_eq!(cursor(&editor, cx), at);
}

#[gpui_kit::test]
fn a_closed_callout_opens_when_find_hits_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "x\n\n> [!note]- T\n> corpo secreto\n");
    assert!(!shown(&editor, cx).iter().any(|t| t.contains("secreto")));
    keys(cx, "ctrl-f");
    type_text(cx, "secreto");
    assert!(shown(&editor, cx).iter().any(|t| t.contains("secreto")));
}

const LIST: &str = "- um\n  - filha\n- irma\n";

#[gpui_kit::test]
fn folding_a_list_item_hides_its_child_and_keeps_the_file(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, LIST);
    fold(cx, 0);
    let shown_now = shown(&editor, cx);
    assert!(!shown_now.iter().any(|t| t == "filha"), "{shown_now:?}");
    assert!(shown_now.iter().any(|t| t == "irma"), "{shown_now:?}");
    set_cursor(&editor, cx, 3);
    keys(cx, "down");
    assert_eq!(cursor(&editor, cx), LIST.find("- irma").unwrap_or(0) + 3);
    assert!(!hidden_cursor(&editor, cx));
    assert_eq!(text(&editor, cx), LIST);
    fold(cx, 0);
    assert!(shown(&editor, cx).iter().any(|t| t == "filha"));
}

#[gpui_kit::test]
fn a_saved_list_fold_is_restored_on_reopen(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, LIST);
    editor.update(cx, |editor, cx| editor.set_folded_lines(&[0], cx));
    settle(cx);
    assert!(!shown(&editor, cx).iter().any(|t| t == "filha"));
    assert_eq!(editor.read_with(cx, |e, _| e.folded_lines()), vec![0]);
}
