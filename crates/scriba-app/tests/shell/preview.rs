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
    elapse(cx, 400);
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

fn active_note(shell: &Shell, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |shell, _| shell.active_path().map(|p| p.to_string()))
}

#[gpui_kit::test]
fn opening_the_note_closes_the_preview(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 500);
    assert!(visible(&shell, cx));
    click_text(&shell, cx, "B#", Modifiers::default());
    assert_eq!(active_note(&shell, cx).as_deref(), Some("B.md"));
    assert!(!visible(&shell, cx));
}

#[gpui_kit::test]
fn clicking_before_the_delay_never_shows_the_preview(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    click_text(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 600);
    assert_eq!(active_note(&shell, cx).as_deref(), Some("B.md"));
    assert!(!visible(&shell, cx));
}

#[gpui_kit::test]
fn a_note_outside_the_index_shows_nothing(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    let anchor = gpui_kit::Bounds::new(
        gpui_kit::point(gpui_kit::px(10.), gpui_kit::px(10.)),
        gpui_kit::size(gpui_kit::px(40.), gpui_kit::px(16.)),
    );
    let ghost = scriba_core::vault::VaultPath::new("Z.md").unwrap();
    on_shell(&shell, cx, |shell, _, cx| {
        shell.preview_note(&ghost, None, anchor, cx)
    });
    elapse(cx, 600);
    assert!(!visible(&shell, cx));
}

#[gpui_kit::test]
fn the_card_flips_above_a_link_near_the_bottom(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    let height = cx.update(|window, _| window.viewport_size().height);
    let link = gpui_kit::Bounds::new(
        gpui_kit::point(gpui_kit::px(100.), height - gpui_kit::px(40.)),
        gpui_kit::size(gpui_kit::px(60.), gpui_kit::px(16.)),
    );
    let b = scriba_core::vault::VaultPath::new("B.md").unwrap();
    on_shell(&shell, cx, |shell, _, cx| {
        shell.preview_note(&b, None, link, cx)
    });
    elapse(cx, 500);
    let card = cx.debug_bounds("hover-preview").expect("hover-preview");
    assert!(!card.intersects(&link), "{card:?} cobre {link:?}");
}

fn card_center(cx: &mut VisualTestContext) -> gpui_kit::Point<gpui_kit::Pixels> {
    cx.debug_bounds("hover-preview")
        .expect("hover-preview")
        .center()
}

#[gpui_kit::test]
fn clicking_the_preview_opens_the_section_and_closes_it(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 500);
    let at = card_center(cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(active_note(&shell, cx).as_deref(), Some("B.md"));
    assert!(!visible(&shell, cx));
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let cursor = editor.read_with(cx, |editor, _| editor.cursor());
    assert_eq!(cursor, B.find("## Decisões").unwrap());
}

#[gpui_kit::test]
fn going_straight_to_the_card_keeps_it_open(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 500);
    let at = card_center(cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    settle(cx);
    elapse(cx, 600);
    assert!(visible(&shell, cx));
}

#[gpui_kit::test]
fn reaching_the_preview_in_time_keeps_it_open(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 500);
    hover(&shell, cx, "veja", Modifiers::default());
    elapse(cx, 200);
    let at = card_center(cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    settle(cx);
    elapse(cx, 600);
    assert!(visible(&shell, cx));
    cx.simulate_mouse_move(
        gpui_kit::point(gpui_kit::px(1.), gpui_kit::px(1.)),
        None,
        Modifiers::default(),
    );
    settle(cx);
    assert!(!visible(&shell, cx));
}

#[gpui_kit::test]
fn escape_closes_only_the_preview(cx: &mut TestAppContext) {
    let dir = notes();
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 500);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!visible(&shell, cx));
    assert_eq!(active_note(&shell, cx).as_deref(), Some("A.md"));
    elapse(cx, 600);
    assert!(!visible(&shell, cx));
}

#[gpui_kit::test]
fn a_missing_block_says_so_with_the_note_name(cx: &mut TestAppContext) {
    let dir = vault(&[("A.md", "veja [[B#^nao]]\n"), ("B.md", B)]);
    let (shell, cx) = open_a(Settings::default(), &dir, cx);
    hover(&shell, cx, "B#", Modifiers::default());
    elapse(cx, 500);
    let text = shell.read_with(cx, |shell, cx| shell.preview_text(cx));
    let expected = scriba_app::i18n::tf("preview.block_missing", &[("id", "nao"), ("note", "B")]);
    assert_eq!(text.as_deref(), Some(expected.as_ref()));
}

fn hover_selector(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx.debug_bounds(selector).expect(selector).center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn hovering_a_backlink_previews_the_source_scrolled_to_the_link(cx: &mut TestAppContext) {
    let a = format!("# A\n\n{}\nvolta para [[B]]\n", "enchimento\n".repeat(60));
    let dir = vault(&[("A.md", &a), ("B.md", B)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "B.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("backlinks", window, cx)
    });
    hover_selector(cx, "link-2");
    elapse(cx, 500);
    assert!(visible(&shell, cx));
    let text = shell.read_with(cx, |shell, cx| shell.preview_text(cx));
    assert_eq!(text.as_deref(), Some(a.as_str()));
    let editor = shell.read_with(cx, |shell, _| shell.preview_editor().cloned().unwrap());
    let at = a.find("[[B]]").unwrap();
    assert_eq!(editor.read_with(cx, |editor, _| editor.cursor()), at);
    cx.simulate_mouse_move(
        gpui_kit::point(gpui_kit::px(1.), gpui_kit::px(1.)),
        None,
        Modifiers::default(),
    );
    settle(cx);
    assert!(!visible(&shell, cx));
}

#[gpui_kit::test]
fn hovering_a_search_result_previews_its_note_and_leaving_closes(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "nada\n"), ("b.md", "um\n\numa agulha aqui\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-shift-f");
    type_text(cx, "agulha");
    wait(cx, 1);
    hover_selector(cx, "hit-0");
    elapse(cx, 500);
    let text = shell.read_with(cx, |shell, cx| shell.preview_text(cx));
    assert_eq!(text.as_deref(), Some("um\n\numa agulha aqui\n"));
    let editor = shell.read_with(cx, |shell, _| shell.preview_editor().cloned().unwrap());
    let at = "um\n\n".len();
    assert_eq!(editor.read_with(cx, |editor, _| editor.cursor()), at);
    cx.simulate_mouse_move(
        gpui_kit::point(gpui_kit::px(1.), gpui_kit::px(1.)),
        None,
        Modifiers::default(),
    );
    settle(cx);
    assert!(!visible(&shell, cx));
}
