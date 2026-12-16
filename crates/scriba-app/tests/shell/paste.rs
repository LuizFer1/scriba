use super::*;

#[gpui_kit::test]
fn ctrl_shift_v_pastes_the_url_raw_over_a_selection(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "veja isto aqui\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    click_text(&shell, cx, "isto", Modifiers::none());
    let at = editor.read_with(cx, |editor, _| editor.text().find("isto").unwrap());
    editor.update(cx, |editor, cx| editor.select(at..at + 4, cx));
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
        "https://x.y".to_owned(),
    ));
    keys(cx, "ctrl-shift-v");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_owned()),
        "veja https://x.y aqui\n"
    );
}
