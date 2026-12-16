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

#[gpui_kit::test]
fn an_unsigned_callout_opens_expanded(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "> [!note] T\n> corpo\n\nfora");
    assert!(has_body(&editor, cx));
}

#[gpui_kit::test]
fn typing_the_body_of_a_minus_callout_opens_it_under_the_cursor(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "> [!note]- T");
    let end = text(&editor, cx).len();
    set_cursor(&editor, cx, end);
    type_text(cx, "\n> corpo");
    assert!(text(&editor, cx).ends_with("corpo"));
    let shown = editor.read_with(cx, |editor, _| editor.displayed_texts());
    assert!(shown.iter().any(|t| t.contains("corpo")), "{shown:?}");
}

#[gpui_kit::test]
fn editing_the_sign_after_a_click_follows_what_is_written(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, CLOSED);
    click_arrow(cx);
    let at = place(&editor, cx, "-") + 1;
    set_cursor(&editor, cx, at);
    keys(cx, "backspace");
    assert!(has_body(&editor, cx), "sem sinal, abre");

    let (editor, cx) = open(cx, "> [!tip]+ Dica\n> corpo\n\nfora");
    click_arrow(cx);
    assert!(!has_body(&editor, cx));
    let at = place(&editor, cx, "+") + 1;
    set_cursor(&editor, cx, at);
    keys(cx, "backspace");
    type_text(cx, "-");
    assert!(!has_body(&editor, cx), "o - escrito manda");
}

#[gpui_kit::test]
fn set_text_with_other_content_resets_the_clicks(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, CLOSED);
    click_arrow(cx);
    editor.update(cx, |editor, cx| {
        editor.set_text("> [!warning]- Atenção\n> corpo\n\nfora!", cx)
    });
    settle(cx);
    assert!(!has_body(&editor, cx));
}
