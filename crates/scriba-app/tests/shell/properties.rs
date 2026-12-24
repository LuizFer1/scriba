use gpui_kit::test::TestWindowExt as _;
use scriba_app::settings::{DefaultMode, PropertiesView};
use scriba_app::views::event_facts;
use scriba_core::dates::When;
use scriba_core::frontmatter::PropertyType;

use super::*;

const MEETING: &str =
    "---\ntype: event\nstart: 2026-03-12T09:00\nend: 2026-03-12T10:00\n---\n\ncorpo\n";

/// Os dias, no índice do vault, em que começa cada evento.
fn event_days(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| {
        let scan = cx.global::<Services>().scan.clone();
        event_facts::events(scan.read(cx))
            .map(|(_, event)| match event.start {
                When::Date(day) => day.to_string(),
                When::DateTime(at) => at.date().to_string(),
            })
            .collect()
    })
}

#[gpui_kit::test]
fn editing_the_start_of_an_event_note_moves_it_in_the_calendar(cx: &mut TestAppContext) {
    let dir = vault(&[("Eventos/Reunião.md", MEETING)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Eventos/Reunião.md");
    assert_eq!(event_days(cx), ["2026-03-12"]);

    click_text(&shell, cx, "corpo", Modifiers::none());
    let field = cx.debug_bounds("property-date-1").expect("campo start");
    cx.simulate_click(field.center(), Modifiers::none());
    settle(cx);
    cx.update(|window, cx| window.click("calendar-2026-03-10-0-1", cx));
    settle(cx);
    wait(cx, 5);

    let written = content(&dir, "Eventos/Reunião.md");
    assert_eq!(written, MEETING.replace("03-12T09", "03-10T09"));
    assert_eq!(event_days(cx), ["2026-03-10"]);
}

const NOTE: &str = "---\nstatus: aberto\nhoras: 3\n---\n\ncorpo\n";

/// Abre o menu da linha `row` e escolhe o item `item` (e, num submenu, `sub`).
fn pick(cx: &mut VisualTestContext, row: usize, item: usize, sub: Option<usize>) {
    cx.update(|window, cx| window.click(format!("property-menu-{row}"), cx));
    settle(cx);
    cx.update(|window, cx| window.within("popup-menu").click(item, cx));
    settle(cx);
    if let Some(sub) = sub {
        cx.update(|window, cx| window.within("submenu").click(sub, cx));
        settle(cx);
    }
}

fn open_properties<'a>(
    cx: &'a mut TestAppContext,
    dir: &TempDir,
) -> (Shell, &'a mut VisualTestContext) {
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    click_text(&shell, cx, "corpo", Modifiers::none());
    (shell, cx)
}

#[gpui_kit::test]
fn changing_the_type_of_a_property_writes_types_json(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (_, cx) = open_properties(cx, &dir);
    pick(cx, 1, 2, Some(0));
    let types = content(&dir, ".scriba/types.json");
    assert!(types.contains("\"horas\": \"text\""), "{types}");
    assert_eq!(content(&dir, "a.md"), NOTE);
    // o campo agora é de texto: aceita o que um número recusaria
    let field = cx.debug_bounds("property-1-horas").expect("campo horas");
    cx.simulate_click(field.center(), Modifiers::none());
    keys(cx, "ctrl-a");
    type_text(cx, "muitas");
    keys(cx, "enter");
    wait(cx, 5);
    assert_eq!(content(&dir, "a.md"), NOTE.replace("3\n", "muitas\n"));
}

#[gpui_kit::test]
fn renaming_a_property_keeps_its_row(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (_, cx) = open_properties(cx, &dir);
    pick(cx, 0, 0, None);
    keys(cx, "ctrl-a");
    type_text(cx, "estado");
    keys(cx, "enter");
    wait(cx, 5);
    assert_eq!(content(&dir, "a.md"), NOTE.replace("status", "estado"));
}

#[gpui_kit::test]
fn removing_a_property_drops_only_its_lines(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (_, cx) = open_properties(cx, &dir);
    pick(cx, 0, 1, None);
    wait(cx, 5);
    assert_eq!(content(&dir, "a.md"), NOTE.replace("status: aberto\n", ""));
}

#[gpui_kit::test]
fn the_add_button_appends_a_property(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (_, cx) = open_properties(cx, &dir);
    cx.update(|window, cx| window.click("property-add", cx));
    wait(cx, 5);
    assert_eq!(
        content(&dir, "a.md"),
        NOTE.replace("3\n", "3\nproperty: \"\"\n")
    );
}

#[gpui_kit::test]
fn an_adhoc_vault_changes_the_type_without_writing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_vault(window, cx)
    });
    let _ = std::fs::remove_dir_all(dir.path().join(".scriba"));
    on_shell(&shell, cx, |shell, window, cx| {
        shell.switch_vault(
            dir.path().to_owned(),
            VaultMode::Standalone,
            None,
            window,
            cx,
        );
    });
    open_note(&shell, cx, "a.md");
    click_text(&shell, cx, "corpo", Modifiers::none());
    pick(cx, 1, 2, Some(0));
    let ty = cx.update(|_, cx| shell.read(cx).store().read(cx).type_of("horas"));
    assert_eq!(ty, Some(PropertyType::Text));
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_vault(window, cx)
    });
    assert!(!dir.path().join(".scriba").exists());
}

#[gpui_kit::test]
fn reading_mode_has_no_property_menu(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open_properties(cx, &dir);
    assert!(cx.debug_bounds("property-menu-box-0").is_some());
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.update(cx, |e, cx| e.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert!(cx.debug_bounds("property-menu-box-0").is_none());
}

fn set_properties(cx: &mut VisualTestContext, view: PropertiesView) {
    cx.update(|_, cx| app::update_settings(cx, |s| s.editor.properties = view));
    settle(cx);
}

#[gpui_kit::test]
fn hidden_properties_vanish_without_reopening_the_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open_properties(cx, &dir);
    assert!(cx.debug_bounds("property-1-horas").is_some());
    set_properties(cx, PropertiesView::Hidden);
    assert!(cx.debug_bounds("property-1-horas").is_none());
    set_properties(cx, PropertiesView::Source);
    assert!(cx.debug_bounds("property-1-horas").is_none());
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let yaml = editor.read_with(cx, |e, _| e.bounds_for_offset(NOTE.find("horas").unwrap()));
    assert!(yaml.is_some());
    set_properties(cx, PropertiesView::Visible);
    assert!(cx.debug_bounds("property-1-horas").is_some());
}

#[gpui_kit::test]
fn a_new_tab_opens_in_the_default_mode(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let mut settings = Settings::default();
    settings.editor.default_mode = DefaultMode::Reading;
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.mode()),
        EditorMode::Reading
    );
}

#[gpui_kit::test]
fn arrow_up_in_source_properties_enters_the_frontmatter(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open_properties(cx, &dir);
    set_properties(cx, PropertiesView::Hidden);
    set_properties(cx, PropertiesView::Source);
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.simulate_keystrokes("up");
    settle(cx);
    let body = NOTE.find("corpo").unwrap();
    assert!(editor.read_with(cx, |editor, _| editor.cursor()) < body);
}

#[gpui_kit::test]
fn hidden_properties_also_vanish_in_reading_mode(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", NOTE)]);
    let (shell, cx) = open_properties(cx, &dir);
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.update(cx, |e, cx| e.set_mode(EditorMode::Reading, cx));
    set_properties(cx, PropertiesView::Hidden);
    assert!(cx.debug_bounds("property-1-horas").is_none());
    assert!(cx.debug_bounds("property-menu-box-0").is_none());
}
