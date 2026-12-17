use super::*;

fn memory(cx: &mut VisualTestContext) -> (Vec<String>, Vec<String>) {
    cx.update(|_, cx| {
        let palette = &app::settings(cx).palette;
        (palette.pinned.clone(), palette.recent.clone())
    })
}

fn two_notes() -> TempDir {
    vault(&[("a.md", ""), ("b.md", "")])
}

#[gpui_kit::test]
fn confirming_a_command_remembers_it_but_a_shortcut_does_not(cx: &mut TestAppContext) {
    let dir = two_notes();
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-shift-t");
    assert!(memory(cx).1.is_empty());
    run_from_palette(cx, "calendar.cmd.open");
    assert_eq!(memory(cx).1, ["calendar.open"]);
}

#[gpui_kit::test]
fn ctrl_shift_enter_pins_the_row_without_splitting(cx: &mut TestAppContext) {
    let dir = two_notes();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    open_note(&shell, cx, "b.md");
    keys(cx, "ctrl-p");
    keys(cx, "escape");
    keys(cx, "ctrl-tab");
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"), "control");
    keys(cx, "ctrl-tab");
    keys(cx, "ctrl-p");
    type_text(cx, &scriba_app::i18n::t("tasks.cmd.open"));
    keys(cx, "ctrl-shift-enter");
    assert_eq!(memory(cx).0, ["tasks.open"]);
    keys(cx, "escape");
    keys(cx, "escape");
    assert!(!has_dialog(cx), "dialog still open");
    // Num painel só, Ctrl+Tab troca de aba; num dividido ficaria em b.md.
    keys(cx, "ctrl-tab");
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
    keys(cx, "ctrl-p");
    type_text(cx, &scriba_app::i18n::t("tasks.cmd.open"));
    keys(cx, "ctrl-shift-enter");
    assert!(memory(cx).0.is_empty());
}

#[gpui_kit::test]
fn a_pinned_command_survives_a_restart(cx: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let dir = two_notes();
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-p");
    type_text(cx, &scriba_app::i18n::t("tasks.cmd.open"));
    keys(cx, "ctrl-shift-enter");
    let saved = cx.update(|_, cx| app::settings(cx).clone());
    assert_eq!(saved.palette.pinned, ["tasks.open"]);
    // Reinício: outro app com as Settings salvas; o fixado é a primeira linha.
    let (_shell, cx) = open(cx_b, saved, dir.path());
    keys(cx, "ctrl-p");
    keys(cx, "enter");
    assert_eq!(memory(cx).1, ["tasks.open"]);
}

#[gpui_kit::test]
fn the_empty_palette_lists_pinned_before_recent(cx: &mut TestAppContext) {
    let dir = two_notes();
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    keys(cx, "ctrl-p");
    type_text(cx, &scriba_app::i18n::t("tasks.cmd.open"));
    keys(cx, "ctrl-shift-enter");
    keys(cx, "escape");
    keys(cx, "escape");
    run_from_palette(cx, "calendar.cmd.open");
    // A primeira linha é o fixado; confirmá-la o põe no topo dos recentes.
    keys(cx, "ctrl-p");
    keys(cx, "enter");
    assert_eq!(memory(cx).1, ["tasks.open", "calendar.open"]);
    // A segunda linha, já na seção Recentes, é o calendário.
    keys(cx, "ctrl-p");
    keys(cx, "down");
    keys(cx, "enter");
    assert_eq!(memory(cx).1, ["calendar.open", "tasks.open"]);
}

#[gpui_kit::test]
fn the_palette_footer_shows_the_three_keys(cx: &mut TestAppContext) {
    let dir = two_notes();
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    assert!(cx.debug_bounds("palette-footer").is_none());
    keys(cx, "ctrl-p");
    assert!(cx.debug_bounds("palette-footer").is_some());
}
