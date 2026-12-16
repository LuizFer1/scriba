use super::*;

use scriba_core::preview::CalloutKind;

#[gpui_kit::test]
fn the_title_hides_the_marker_until_the_cursor_enters(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "> [!warning]- Atenção\n> corpo\n\nfora");
    place(&editor, cx, "fora");
    let shown = editor.read_with(cx, |editor, _| editor.displayed_texts());
    assert!(shown.iter().any(|text| text == "Atenção"), "{shown:?}");
    assert!(shown.iter().all(|text| !text.contains("[!warning]")));
    assert!(cx.debug_bounds("callout-icon-warning").is_some());

    place(&editor, cx, "Atenção");
    let shown = editor.read_with(cx, |editor, _| editor.displayed_texts());
    assert!(
        shown.iter().any(|text| text.contains("[!warning]-")),
        "{shown:?}"
    );
    assert!(cx.debug_bounds("callout-icon-warning").is_none());
}

#[gpui_kit::test]
fn every_group_has_its_own_icon(cx: &mut TestAppContext) {
    let source: String = CalloutKind::ALL
        .iter()
        .map(|kind| format!("> [!{}] T\n\n", kind.name()))
        .collect::<String>()
        + "fim";
    let (editor, cx) = open(cx, &source);
    place(&editor, cx, "fim");
    for kind in CalloutKind::ALL {
        let selector: &str = Box::leak(format!("callout-icon-{}", kind.name()).into_boxed_str());
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
}

#[gpui_kit::test]
fn without_a_title_the_translated_name_is_shown(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "> [!warning]\n> corpo\n\nfora");
    place(&editor, cx, "fora");
    let width = |cx: &mut VisualTestContext| cx.debug_bounds("callout-name").map(|b| b.size.width);
    let short = width(cx).expect("nome do grupo");
    assert!(short > px(0.), "sem rótulo, cai no nome do tipo");
    editor.update(cx, |editor, cx| {
        let mut labels = EditorLabels::default();
        labels.callouts[CalloutKind::Warning as usize] = "Atenção redobrada".into();
        editor.set_labels(labels, cx);
    });
    settle(cx);
    assert!(width(cx).expect("nome do grupo") > short);
}

const CLOSED: &str = "> [!warning]- Atenção\n> corpo\n\nfora";

fn has_body(editor: &Editor, cx: &mut VisualTestContext) -> bool {
    editor.read_with(cx, |editor, _| {
        editor.displayed_texts().iter().any(|t| t == "corpo")
    })
}

fn click_arrow(cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds("fold-0").expect("seta do callout");
    click(cx, bounds.center());
}

#[gpui_kit::test]
fn a_minus_callout_opens_closed_and_a_click_opens_it_without_editing(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, CLOSED);
    place(&editor, cx, "fora");
    let seen = events(&editor, cx);
    assert!(!has_body(&editor, cx));
    assert!(cx.debug_bounds("callout-icon-warning").is_some());
    click_arrow(cx);
    assert!(has_body(&editor, cx));
    assert_eq!(text(&editor, cx), CLOSED);
    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
}

#[gpui_kit::test]
fn a_plus_callout_opens_open_and_a_click_closes_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "> [!tip]+ Dica\n> corpo\n\nfora");
    assert!(has_body(&editor, cx));
    click_arrow(cx);
    assert!(!has_body(&editor, cx));
}

#[gpui_kit::test]
fn set_text_with_the_same_content_restores_the_written_state(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, CLOSED);
    click_arrow(cx);
    assert!(has_body(&editor, cx));
    editor.update(cx, |editor, cx| editor.set_text(CLOSED, cx));
    settle(cx);
    assert!(!has_body(&editor, cx));
}
