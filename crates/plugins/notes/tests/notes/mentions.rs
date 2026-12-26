use super::*;
use scriba_core::links::LinkStyle;
use scriba_plugin_notes::BACKLINKS;
use scriba_plugin_notes::backlinks::Backlinks;

const NOTES: [(&str, &str); 3] = [
    ("Projeto Atlas.md", "# Projeto Atlas\n"),
    ("Ideias.md", "um artigo útil para o projeto atlas\n"),
    ("Privado/Segredo.md", "o projeto atlas é segredo\n"),
];

fn init(cx: &mut App, settings: Settings, dir: Option<PathBuf>) {
    app::init(cx, settings, dir, &[BACKLINKS]);
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
) -> (Shell, &'a mut VisualTestContext) {
    testing::open(cx, init, settings, folder)
}

fn counts(shell: &Shell, cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| {
        let panel = shell.read(cx).panel::<Backlinks>("backlinks");
        panel.map_or(0, |panel| panel.read(cx).mention_count())
    })
}

fn open_section<'a>(
    cx: &'a mut TestAppContext,
    excluded: &[&str],
) -> (Shell, TempDir, &'a mut VisualTestContext) {
    let dir = vault(&NOTES);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let store = cx.update(|_, cx| shell.read(cx).store().clone());
    let folders: Vec<String> = excluded.iter().map(|f| (*f).to_owned()).collect();
    cx.update(|_, cx| {
        store.update(cx, |store, cx| {
            store.update_config(|config| config.excluded_folders = folders, cx)
        })
    });
    open_note(&shell, cx, "Projeto Atlas.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("backlinks", window, cx)
    });
    (shell, dir, cx)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn nothing_is_computed_while_the_section_is_closed(cx: &mut TestAppContext) {
    let (shell, _dir, cx) = open_section(cx, &[]);
    assert_eq!(counts(&shell, cx), 0);
    click(cx, "mentions-toggle");
    assert_eq!(counts(&shell, cx), 2);
    click(cx, "mentions-toggle");
    assert_eq!(counts(&shell, cx), 0);
}

#[gpui_kit::test]
fn clicking_a_mention_opens_the_note_on_the_excerpt(cx: &mut TestAppContext) {
    let (shell, _dir, cx) = open_section(cx, &["Privado"]);
    click(cx, "mentions-toggle");
    assert_eq!(counts(&shell, cx), 1);
    click(cx, "mention-source-0");
    assert_eq!(active(&shell, cx).as_deref(), Some("Ideias.md"));
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| {
        assert_eq!(&editor.text()[editor.selection()], "projeto atlas")
    });
}

fn link_first(cx: &mut VisualTestContext) {
    click(cx, "mentions-toggle");
    let bounds = cx.debug_bounds("mention-link-0").expect("mention-link-0");
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn link_button_turns_the_mention_into_an_aliased_link(cx: &mut TestAppContext) {
    let (shell, dir, cx) = open_section(cx, &["Privado"]);
    link_first(cx);
    assert_eq!(
        content(&dir, "Ideias.md"),
        "um artigo útil para o [[Projeto Atlas|projeto atlas]]\n"
    );
    assert_eq!(counts(&shell, cx), 0);
    assert_eq!(active(&shell, cx).as_deref(), Some("Projeto Atlas.md"));
}

#[gpui_kit::test]
fn link_button_skips_the_alias_for_the_exact_name(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("Projeto Atlas.md", "# Projeto Atlas\n"),
        ("Ideias.md", "veja Projeto Atlas aqui\n"),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Projeto Atlas.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("backlinks", window, cx)
    });
    link_first(cx);
    assert_eq!(content(&dir, "Ideias.md"), "veja [[Projeto Atlas]] aqui\n");
}

#[gpui_kit::test]
fn link_button_can_be_undone_in_the_open_note(cx: &mut TestAppContext) {
    let (shell, dir, cx) = open_section(cx, &["Privado"]);
    open_note(&shell, cx, "Ideias.md");
    open_note(&shell, cx, "Projeto Atlas.md");
    link_first(cx);
    assert!(content(&dir, "Ideias.md").contains("[[Projeto Atlas|projeto atlas]]"));
    open_note(&shell, cx, "Ideias.md");
    keys(cx, "ctrl-z");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), "um artigo útil para o projeto atlas\n")
    });
}

#[gpui_kit::test]
fn link_button_follows_the_markdown_style(cx: &mut TestAppContext) {
    let (shell, dir, cx) = open_section(cx, &["Privado"]);
    let store = cx.update(|_, cx| shell.read(cx).store().clone());
    cx.update(|_, cx| {
        store.update(cx, |store, cx| {
            store.update_config(|config| config.link_style = LinkStyle::Markdown, cx)
        })
    });
    link_first(cx);
    assert_eq!(
        content(&dir, "Ideias.md"),
        "um artigo útil para o [projeto atlas](Projeto%20Atlas.md)\n"
    );
}
