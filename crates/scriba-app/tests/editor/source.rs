use super::*;

fn numbers(editor: &Editor, cx: &mut VisualTestContext) -> Vec<usize> {
    editor.read_with(cx, |editor, _| editor.line_numbers())
}

fn set_numbers(editor: &Editor, cx: &mut VisualTestContext, on: bool) {
    editor.update(cx, |editor, cx| {
        let options = EditorOptions {
            line_numbers: on,
            ..EditorOptions::default()
        };
        editor.set_options(options, cx);
    });
    settle(cx);
}

#[gpui_kit::test]
fn números_de_linha_na_fonte_com_linha_quebrada_contam_uma_vez(cx: &mut TestAppContext) {
    let long = "palavra ".repeat(30);
    let (editor, cx) = open(cx, &format!("{long}\nseguinte\n"));
    narrow(&editor, cx);
    set_numbers(&editor, cx, true);
    assert!(numbers(&editor, cx).is_empty(), "no Live não há números");
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert!(numbers(&editor, cx).is_empty(), "na Leitura não há números");

    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    settle(cx);
    let (first, last) = (
        position(&editor, cx, 0),
        position(&editor, cx, long.len() - 2),
    );
    assert!(
        last.y - first.y > px(40.),
        "a linha longa quebra em 3 linhas visuais"
    );
    assert_eq!(numbers(&editor, cx), vec![1, 2]);

    set_numbers(&editor, cx, false);
    assert!(numbers(&editor, cx).is_empty());
}
