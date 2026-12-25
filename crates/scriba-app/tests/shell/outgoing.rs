use super::*;
use scriba_app::workspace::views::outgoing::Outgoing;

const NOTES: [(&str, &str); 3] = [
    (
        "Atual.md",
        "[[Ideias]] [[Diario]] [[Plano de marketing]] e a nota Ideias\n",
    ),
    ("Ideias.md", ""),
    ("Diario.md", ""),
];

fn counts(shell: &Shell, cx: &mut VisualTestContext) -> (usize, usize, usize) {
    cx.update(|_, cx| {
        let panel = shell.read(cx).panel::<Outgoing>("outgoing");
        panel.map_or((0, 0, 0), |panel| panel.read(cx).counts())
    })
}

fn open_panel<'a>(
    cx: &'a mut TestAppContext,
    notes: &[(&str, &str)],
    open: Option<&str>,
) -> (Shell, TempDir, &'a mut VisualTestContext) {
    let dir = vault(notes);
    let (shell, cx) = open_shell(cx, dir.path());
    if let Some(path) = open {
        open_note(&shell, cx, path);
    }
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("outgoing", window, cx)
    });
    (shell, dir, cx)
}

fn open_shell<'a>(cx: &'a mut TestAppContext, path: &Path) -> (Shell, &'a mut VisualTestContext) {
    open(cx, Settings::default(), path)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn shows_resolved_and_unresolved_links(cx: &mut TestAppContext) {
    let (shell, _dir, cx) = open_panel(cx, &NOTES, Some("Atual.md"));
    assert_eq!(counts(&shell, cx), (2, 1, 0));
}

#[gpui_kit::test]
fn create_makes_the_missing_note_and_resolves_the_link(cx: &mut TestAppContext) {
    let (shell, dir, cx) = open_panel(cx, &NOTES, Some("Atual.md"));
    click(cx, "create-0");
    assert!(dir.path().join("Plano de marketing.md").is_file());
    open_note(&shell, cx, "Atual.md");
    assert_eq!(counts(&shell, cx), (3, 0, 0));
}

#[gpui_kit::test]
fn link_replaces_the_mention_in_the_text(cx: &mut TestAppContext) {
    let notes = [("Atual.md", "ver Nota aqui\n"), ("Nota.md", "")];
    let (shell, dir, cx) = open_panel(cx, &notes, Some("Atual.md"));
    click(cx, "cited-toggle");
    assert_eq!(counts(&shell, cx), (0, 0, 1));
    click(cx, "cited-link-0");
    assert_eq!(content(&dir, "Atual.md"), "ver [[Nota]] aqui\n");
}

#[gpui_kit::test]
fn without_a_note_it_shows_the_empty_state(cx: &mut TestAppContext) {
    let (shell, _dir, cx) = open_panel(cx, &NOTES, None);
    assert_eq!(counts(&shell, cx), (0, 0, 0));
    assert!(cx.debug_bounds("outgoing-empty").is_some());
}

#[gpui_kit::test]
fn the_empty_workspace_daily_action_opens_the_daily_note(cx: &mut TestAppContext) {
    let dir = vault(&NOTES);
    let (shell, cx) = open_shell(cx, dir.path());
    assert_eq!(active(&shell, cx), None);
    click(cx, "empty-daily");
    assert!(active(&shell, cx).is_some());
}
