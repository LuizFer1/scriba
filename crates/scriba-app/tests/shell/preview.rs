use super::*;

const B: &str = "# B\n\nabertura\n\n## Decisões\n\ntexto da seção com [[Fantasma]]\n";

fn notes() -> TempDir {
    vault(&[
        ("A.md", "veja [[B#Decisões]] e [[C]]\n"),
        ("B.md", B),
        ("C.md", "# C\n"),
    ])
}

fn reading(shell: &Shell, cx: &mut VisualTestContext) {
    on_shell(shell, cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Reading, window, cx)
    });
}

fn hover(shell: &Shell, cx: &mut VisualTestContext, needle: &str, modifiers: Modifiers) {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let bounds = editor.read_with(cx, |editor, _| {
        editor.bounds_for_offset(editor.text().find(needle).unwrap())
    });
    let bounds = bounds.expect("trecho desenhado");
    let at = gpui_kit::point(bounds.origin.x + gpui_kit::px(4.), bounds.center().y);
    cx.simulate_mouse_move(at, None, modifiers);
    settle(cx);
}

fn elapse(cx: &mut VisualTestContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    settle(cx);
}

fn visible(shell: &Shell, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |shell, _| shell.preview_visible())
}

fn open_a<'a>(
    settings: Settings,
    dir: &TempDir,
    cx: &'a mut TestAppContext,
) -> (Shell, &'a mut VisualTestContext) {
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "A.md");
    reading(&shell, cx);
    (shell, cx)
}

#[gpui_kit::test]
fn hovering_a_link_shows_the_note_after_the_delay(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 200);
    assert!(!visible(&shell, cx));
    elapse(cx, 300);
    assert!(visible(&shell, cx));
    let text = shell.read_with(cx, |shell, cx| shell.preview_text(cx));
    assert_eq!(text.as_deref(), Some(B));
    let editor = shell.read_with(cx, |shell, _| shell.preview_editor().cloned().unwrap());
    let at = B.find("## Decisões").unwrap();
    assert_eq!(editor.read_with(cx, |editor, _| editor.cursor()), at);
}

#[gpui_kit::test]
fn leaving_the_link_closes_the_preview(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 500);
    assert!(visible(&shell, cx));
    hover(&shell, cx, "veja", Modifiers::default());
    assert!(!visible(&shell, cx));
}

#[gpui_kit::test]
fn leaving_before_the_delay_shows_nothing(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    hover(&shell, cx, "veja", Modifiers::default());
    elapse(cx, 600);
    assert!(!visible(&shell, cx));
}

#[gpui_kit::test]
fn consecutive_previews_reuse_the_same_editor(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 500);
    let first = shell.read_with(cx, |shell, _| shell.preview_editor_id());
    hover(&shell, cx, "veja", Modifiers::default());
    hover(&shell, cx, "[[C]]", Modifiers::default());
    elapse(cx, 500);
    let text = shell.read_with(cx, |shell, cx| shell.preview_text(cx));
    assert_eq!(text.as_deref(), Some("# C\n"));
    let second = shell.read_with(cx, |shell, _| shell.preview_editor_id());
    assert!(first.is_some());
    assert_eq!(first, second);
}

#[gpui_kit::test]
fn the_setting_turns_the_preview_off(cx: &mut TestAppContext) {
    let dir = notes();
    let mut settings = Settings::default();
    settings.editor.hover_preview = false;
    let (shell, cx) = open_a(settings, &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 600);
    assert!(!visible(&shell, cx));
}

#[gpui_kit::test]
fn a_missing_link_inside_the_preview_is_marked(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 500);
    let editor = shell.read_with(cx, |shell, _| shell.preview_editor().cloned().unwrap());
    editor.read_with(cx, |editor, _| {
        let at = editor.text().find("Fantasma").unwrap();
        assert!(editor.link_is_missing_at(at));
    });
}

#[gpui_kit::test]
fn in_live_the_preview_needs_ctrl(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "A.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Live, window, cx)
    });
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 600);
    assert!(!visible(&shell, cx));
    let ctrl = cx.update(|_, cx| Modifiers::secondary_key(cx));
    hover(&shell, cx, "B#", ctrl);
    elapse(cx, 500);
    assert!(visible(&shell, cx));
}
