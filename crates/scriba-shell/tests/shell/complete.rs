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

const REUNIAO: &str = "# Reunião\n\nficou decidido\n\noutro ^fixo\n";

#[gpui_kit::test]
fn a_block_without_id_gets_one_in_the_target_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("Reunião.md", REUNIAO)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "[[Reunião#^decid");
    keys(cx, "enter");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let text = editor.read_with(cx, |e, _| e.text().to_owned());
    let saved = content(&dir, "Reunião.md");
    let id = saved
        .split_once("ficou decidido ^")
        .and_then(|(_, rest)| rest.split_once('\n'))
        .map(|(id, _)| id.to_owned())
        .unwrap();
    assert_eq!(text, format!("[[Reunião#^{id}]]"));
    assert_eq!(
        saved,
        REUNIAO.replace("decidido", &format!("decidido ^{id}"))
    );
    assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);

    // O link já aponta para o bloco e o clique leva até ele.
    assert!(!super::links::missing(
        &shell,
        cx,
        &format!("Reunião#^{id}")
    ));
    keys(cx, "ctrl-end");
    type_text(cx, "\n\nfim");
    click_text(&shell, cx, "Reunião#^", Modifiers::default());
    assert_eq!(active(&shell, cx).as_deref(), Some("Reunião.md"));
    let at = saved.find("ficou").unwrap();
    let flash = editor_of(&shell, cx).read_with(cx, |e, _| e.flash_range());
    assert_eq!(flash.map(|r| r.start), Some(at));
}

fn editor_of(
    shell: &Shell,
    cx: &mut VisualTestContext,
) -> Entity<scriba_shell::editor::MarkdownEditor> {
    cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap())
}

#[gpui_kit::test]
fn a_block_with_an_id_links_without_touching_the_other_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("Reunião.md", REUNIAO)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "[[Reunião#^outr");
    keys(cx, "enter");
    assert_eq!(
        editor_of(&shell, cx).read_with(cx, |e, _| e.text().to_owned()),
        "[[Reunião#^fixo]]"
    );
    assert_eq!(content(&dir, "Reunião.md"), REUNIAO);
}

/// Reunião aberta com um "x" não gravado, e `[[Reunião#^decid` aceito em a.md.
fn accept_over_unsaved_target(cx: &mut TestAppContext) -> (TempDir, Shell, &mut VisualTestContext) {
    let dir = vault(&[("a.md", ""), ("Reunião.md", REUNIAO)]);
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, "Reunião.md");
    keys(cx, "ctrl-home");
    type_text(cx, "x");
    open_note(&shell, cx, "a.md");
    type_text(cx, "[[Reunião#^decid");
    keys(cx, "enter");
    assert!(has_dialog(cx));
    assert_eq!(content(&dir, "Reunião.md"), REUNIAO);
    (dir, shell, cx)
}

fn click_dialog(cx: &mut VisualTestContext, button: &'static str) {
    let bounds = cx
        .debug_bounds(button)
        .unwrap_or_else(|| panic!("{button} não foi desenhado"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

fn link_id(shell: &Shell, cx: &mut VisualTestContext) -> String {
    let text = editor_of(shell, cx).read_with(cx, |e, _| e.text().to_owned());
    text.strip_prefix("[[Reunião#^")
        .and_then(|rest| rest.strip_suffix("]]"))
        .unwrap()
        .to_owned()
}

#[gpui_kit::test]
fn with_manual_save_saving_the_open_target_writes_the_id_after_the_edit(cx: &mut TestAppContext) {
    let (dir, shell, cx) = accept_over_unsaved_target(cx);
    click_dialog(cx, "save");
    let id = link_id(&shell, cx);
    let saved = content(&dir, "Reunião.md");
    let expected = format!(
        "x{}",
        REUNIAO.replace("decidido", &format!("decidido ^{id}"))
    );
    assert_eq!(saved, expected);
    assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);
}

#[gpui_kit::test]
fn with_manual_save_discarding_the_open_target_still_writes_the_id(cx: &mut TestAppContext) {
    let (dir, shell, cx) = accept_over_unsaved_target(cx);
    click_dialog(cx, "discard");
    let id = link_id(&shell, cx);
    assert_eq!(
        content(&dir, "Reunião.md"),
        REUNIAO.replace("decidido", &format!("decidido ^{id}"))
    );
}

#[gpui_kit::test]
fn a_block_of_the_note_being_edited_gets_its_id_in_the_same_editor(cx: &mut TestAppContext) {
    let dir = vault(&[("Reunião.md", REUNIAO)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Reunião.md");
    keys(cx, "ctrl-end");
    type_text(cx, "\n[[#^decid");
    keys(cx, "enter");
    assert!(!has_dialog(cx));
    let text = editor_of(&shell, cx).read_with(cx, |e, _| e.text().to_owned());
    let (_, rest) = text.split_once("ficou decidido ^").unwrap();
    let id: String = rest.chars().take_while(|c| c.is_alphanumeric()).collect();
    assert!(text.ends_with(&format!("[[Reunião#^{id}]]")), "{text}");
}

#[gpui_kit::test]
fn a_target_that_changed_on_disk_is_left_alone_with_an_error(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", ""), ("Reunião.md", REUNIAO)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "[[Reunião#^decid");
    let changed = REUNIAO.replace("decidido", "resolvido");
    std::fs::write(dir.path().join("Reunião.md"), &changed).unwrap();
    keys(cx, "enter");
    assert_eq!(content(&dir, "Reunião.md"), changed);
    let shown = cx.update(|window, cx| window.notifications(cx).len());
    assert_eq!(shown, 1, "o erro aparece");
    let text = editor_of(&shell, cx).read_with(cx, |e, _| e.text().to_owned());
    assert!(
        text.starts_with("[[Reunião#^") && text.ends_with("]]"),
        "{text}"
    );
}
