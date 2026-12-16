use super::*;
use scriba_core::links::{LinkFormat, LinkStyle};

const ATLAS: &str = "---\naliases: [Mapa]\n---\n# Projeto Atlas\n\n## Decisões\n";

fn configure(shell: &Shell, cx: &mut VisualTestContext, style: LinkStyle, format: LinkFormat) {
    let store = cx.update(|_, cx| shell.read(cx).store().clone());
    cx.update(|_, cx| {
        store.update(cx, |store, cx| {
            store.update_config(
                |config| {
                    config.link_style = style;
                    config.link_format = format;
                    config.excluded_folders = vec!["Privado".into()];
                },
                cx,
            )
        })
    });
    settle(cx);
}

/// Abre `note` (vazia) com o vault de exemplo e digita `typed`; devolve o texto.
fn complete(
    style: LinkStyle,
    format: LinkFormat,
    note: &str,
    typed: &str,
    cx: &mut TestAppContext,
) -> (String, Vec<String>) {
    let dir = vault(&[
        ("Projeto Atlas.md", ATLAS),
        ("Notas/Ideia.md", "# Ideia\n"),
        ("Privado/Atlas secreto.md", "# Segredo\n"),
        (note, ""),
    ]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    configure(&shell, cx, style, format);
    open_note(&shell, cx, note);
    type_text(cx, typed);
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let items = editor.read_with(cx, |e, _| {
        e.completion_items().iter().map(|i| i.to_string()).collect()
    });
    keys(cx, "enter");
    (editor.read_with(cx, |e, _| e.text().to_owned()), items)
}

fn wiki(note: &str, typed: &str, cx: &mut TestAppContext) -> (String, Vec<String>) {
    complete(LinkStyle::Wiki, LinkFormat::Shortest, note, typed, cx)
}

#[gpui_kit::test]
fn typing_a_name_and_pressing_enter_inserts_the_wikilink(cx: &mut TestAppContext) {
    let (text, items) = wiki("a.md", "[[atl", cx);
    assert_eq!(text, "[[Projeto Atlas]]");
    assert!(items.iter().all(|item| !item.contains("secreto")));
}

#[gpui_kit::test]
fn a_heading_is_offered_after_the_hash(cx: &mut TestAppContext) {
    let (text, items) = wiki("a.md", "[[Projeto Atlas#dec", cx);
    assert_eq!(items, ["Decisões"]);
    assert_eq!(text, "[[Projeto Atlas#Decisões]]");
}

#[gpui_kit::test]
fn markdown_style_with_relative_format_climbs_out_of_the_folder(cx: &mut TestAppContext) {
    let (text, _) = complete(
        LinkStyle::Markdown,
        LinkFormat::Relative,
        "sub/b.md",
        "[[atl",
        cx,
    );
    assert_eq!(text, "[Projeto Atlas](../Projeto%20Atlas.md)");
}

#[gpui_kit::test]
fn absolute_format_writes_the_whole_path(cx: &mut TestAppContext) {
    let (text, _) = complete(
        LinkStyle::Wiki,
        LinkFormat::Absolute,
        "sub/b.md",
        "[[ide",
        cx,
    );
    assert_eq!(text, "[[Notas/Ideia]]");
}

#[gpui_kit::test]
fn create_inserts_the_link_without_creating_the_file(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "[[Nova");
    keys(cx, "enter");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    assert_eq!(editor.read_with(cx, |e, _| e.text().to_owned()), "[[Nova]]");
    assert!(!dir.path().join("Nova.md").exists());
}

#[gpui_kit::test]
fn an_alias_inserts_the_link_with_the_alias(cx: &mut TestAppContext) {
    let (text, _) = wiki("a.md", "[[Map", cx);
    assert_eq!(text, "[[Projeto Atlas|Mapa]]");
}
