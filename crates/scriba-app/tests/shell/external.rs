use scriba_app::single_instance::{Action, External};

use super::*;

fn run(shell: &Shell, cx: &mut VisualTestContext, vault: &Path, action: Action, from_link: bool) {
    let external = External {
        vault: vault.to_owned(),
        action,
        from_link,
    };
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.run_external(external, window, cx));
    });
    settle(cx);
}

fn open_action(target: &str, create: bool) -> Action {
    Action::Open {
        target: target.into(),
        create,
    }
}

fn new_action(name: &str, content: &str) -> Action {
    Action::New {
        name: name.into(),
        content: content.into(),
    }
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn an_open_request_opens_the_note_as_the_active_tab(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("b.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    run(&shell, cx, dir.path(), open_action("b", false), true);
    assert_eq!(active(&shell, cx).as_deref(), Some("b.md"));
    assert_eq!(tabs(&shell, cx), ["a.md", "b.md"]);
}

#[gpui_kit::test]
fn opening_a_missing_note_warns_and_creates_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), open_action("fantasma", false), true);
    assert!(!dir.path().join("fantasma.md").exists());
    assert!(tabs(&shell, cx).is_empty());
    assert!(cx.update(|window, cx| window.notifications(cx).len()) > 0);
}

#[gpui_kit::test]
fn open_with_create_makes_an_empty_note_and_opens_it(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), open_action("nova", true), true);
    assert_eq!(content(&dir, "nova.md"), "");
    assert_eq!(active(&shell, cx).as_deref(), Some("nova.md"));
}

#[gpui_kit::test]
fn a_new_note_from_a_link_is_created_only_after_accepting(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(
        &shell,
        cx,
        dir.path(),
        new_action("ideia", "# Ideia\n"),
        true,
    );
    assert!(has_dialog(cx));
    assert!(cx.debug_bounds("external-content").is_some());
    assert!(!dir.path().join("ideia.md").exists());
    click(cx, "external-ok");
    assert!(!has_dialog(cx));
    assert_eq!(content(&dir, "ideia.md"), "# Ideia\n");
    assert_eq!(active(&shell, cx).as_deref(), Some("ideia.md"));
}

#[gpui_kit::test]
fn declining_or_escape_creates_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), new_action("ideia", "x"), true);
    click(cx, "external-cancel");
    assert!(!has_dialog(cx));
    run(&shell, cx, dir.path(), new_action("ideia", "x"), true);
    keys(cx, "escape");
    assert!(!has_dialog(cx));
    assert!(!dir.path().join("ideia.md").exists());
    assert!(tabs(&shell, cx).is_empty());
}

#[gpui_kit::test]
fn a_new_note_from_the_command_line_is_created_without_a_dialog(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), new_action("ideia", "oi"), false);
    assert!(!has_dialog(cx));
    assert_eq!(content(&dir, "ideia.md"), "oi");
    assert_eq!(active(&shell, cx).as_deref(), Some("ideia.md"));
}

#[gpui_kit::test]
fn a_new_note_never_overwrites_an_existing_one(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "original")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run(&shell, cx, dir.path(), new_action("a", "troca"), false);
    run(&shell, cx, dir.path(), new_action("a", "troca"), true);
    assert!(!has_dialog(cx));
    assert_eq!(content(&dir, "a.md"), "original");
}

#[gpui_kit::test]
fn an_open_request_in_another_vault_switches_to_it(cx: &mut TestAppContext) {
    let first = vault(&[("a.md", "")]);
    let second = vault(&[("outra.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), first.path());
    run(&shell, cx, second.path(), open_action("outra", false), true);
    assert_eq!(active(&shell, cx).as_deref(), Some("outra.md"));
    let root = cx.update(|_, cx| {
        shell
            .read(cx)
            .vault()
            .read(cx)
            .fs
            .as_ref()
            .map(|fs| fs.root().to_owned())
    });
    assert_eq!(
        root,
        scriba_app::workspace::fs::VaultFs::open(second.path())
            .ok()
            .map(|fs| fs.root().to_owned())
    );
}
