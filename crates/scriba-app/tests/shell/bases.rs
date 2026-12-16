use super::*;

const BASE: &str = "filters:\n  and:\n    - 'file.ext == \"md\"'\n";

fn mode(shell: &Shell, cx: &mut VisualTestContext) -> NoteMode {
    cx.update(|_, cx| shell.read(cx).mode(cx))
}

#[gpui_kit::test]
fn opening_a_base_creates_a_source_tab_with_its_text(cx: &mut TestAppContext) {
    let dir = vault(&[("x.base", BASE), ("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "x.base");
    assert_eq!(tabs(&shell, cx), ["x.base"]);
    assert_eq!(mode(&shell, cx), NoteMode::Source);
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert_eq!(text.as_deref(), Some(BASE));
}

#[gpui_kit::test]
fn clicking_a_base_link_opens_its_tab(cx: &mut TestAppContext) {
    let dir = vault(&[("x.base", BASE), ("a.md", "# A\n\nveja [[x.base]]\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    click_text(&shell, cx, "x.base", Modifiers::default());
    assert_eq!(active(&shell, cx).as_deref(), Some("x.base"));
}

#[gpui_kit::test]
fn a_base_tab_comes_back_with_the_vault_and_bytes_stay_intact(cx: &mut TestAppContext) {
    let dir = vault(&[("x.base", BASE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "x.base");
    let other = vault(&[]);
    for folder in [other.path(), dir.path()] {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_external(folder, window, cx));
        });
        settle(cx);
    }
    assert_eq!(tabs(&shell, cx), ["x.base"]);
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_active_tab(window, cx)
    });
    assert_eq!(content(&dir, "x.base"), BASE);
}

#[gpui_kit::test]
fn open_external_accepts_a_base_inside_the_vault(cx: &mut TestAppContext) {
    let dir = vault(&[("x.base", BASE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let file = dir.path().join("x.base");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_external(&file, window, cx)
    });
    assert_eq!(tabs(&shell, cx), ["x.base"]);
}
