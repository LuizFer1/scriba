use super::*;

const URL: &str = "https://github.com/zed-industries/gpui";

fn paste_over(editor: &Editor, cx: &mut VisualTestContext, selected: &str, clip: &str) {
    let at = place(editor, cx, selected);
    editor.update(cx, |editor, cx| editor.select(at..at + selected.len(), cx));
    cx.write_to_clipboard(ClipboardItem::new_string(clip.to_owned()));
    keys(cx, "ctrl-v");
}

#[gpui_kit::test]
fn pasting_a_url_over_a_selection_makes_a_link_undone_in_one_step(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "veja documentação do GPUI aqui");
    paste_over(&editor, cx, "documentação do GPUI", URL);
    assert_eq!(
        text(&editor, cx),
        format!("veja [documentação do GPUI]({URL}) aqui")
    );
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "veja documentação do GPUI aqui");
    assert_eq!(selected(&editor, cx), "documentação do GPUI");
}

#[gpui_kit::test]
fn pasting_a_url_without_selection_inserts_it_raw(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "veja  aqui");
    set_cursor(&editor, cx, 5);
    cx.write_to_clipboard(ClipboardItem::new_string(URL.to_owned()));
    keys(cx, "ctrl-v");
    assert_eq!(text(&editor, cx), format!("veja {URL} aqui"));
}

#[gpui_kit::test]
fn pasting_an_unopenable_url_replaces_the_selection(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "veja isto aqui");
    paste_over(&editor, cx, "isto", "ftp://x");
    assert_eq!(text(&editor, cx), "veja ftp://x aqui");
}
