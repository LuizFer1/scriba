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
