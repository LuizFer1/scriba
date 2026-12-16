use super::*;

fn numbers(editor: &Editor, cx: &mut VisualTestContext) -> Vec<usize> {
    editor.read_with(cx, |editor, _| {
        editor.line_numbers().into_iter().map(|(n, _)| n).collect()
    })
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
    assert_eq!(numbers(&editor, cx), vec![1, 2, 3]);
    let first_y = editor.read_with(cx, |editor, _| editor.line_numbers()[0].1);
    assert!(
        (first_y - (first.y - px(8.))).abs() < px(20.),
        "número na primeira linha visual"
    );
    let indent_on = position(&editor, cx, 0).x;

    set_numbers(&editor, cx, false);
    assert!(numbers(&editor, cx).is_empty());
    assert!(
        position(&editor, cx, 0).x < indent_on,
        "desligar remove o recuo"
    );
}

#[gpui_kit::test]
fn números_de_linha_documento_vazio_tem_a_linha_1(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    set_numbers(&editor, cx, true);
    assert_eq!(numbers(&editor, cx), vec![1]);
}
