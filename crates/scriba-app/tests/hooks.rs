//! Os ganchos que o shell oferece às vistas de funcionalidades: indicadores na
//! barra de status, edição com desfazer e a pasta de eventos do vault.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use jiff::civil::date;
use scriba_app::app;
use scriba_app::settings::Settings;
use scriba_app::views::{self, TASKS_VIEW};
use scriba_app::workspace::Workspace;
use scriba_app::workspace::note_view::NoteMode;
use scriba_core::vault::VaultPath;
use tempfile::TempDir;

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.run_until_parked();
}

fn keys(cx: &mut VisualTestContext, keystrokes: &str) {
    cx.simulate_keystrokes(keystrokes);
    settle(cx);
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    notes: &[(&str, &str)],
) -> (TempDir, Entity<Workspace>, &'a mut VisualTestContext) {
    let vault = tempfile::tempdir().unwrap();
    for (path, content) in notes {
        std::fs::write(vault.path().join(path), content).unwrap();
    }
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(cx, Settings::default(), None);
    });
    let slot: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::default();
    let out = slot.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *out.borrow_mut() = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    let shell = slot.borrow().clone().unwrap();
    let folder = vault.path().to_owned();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&folder, window, cx));
    });
    settle(cx);
    (vault, shell, cx)
}

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

fn open_note(shell: &Entity<Workspace>, cx: &mut VisualTestContext, name: &str) {
    let path = path(name);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(cx);
}

fn text(shell: &Entity<Workspace>, cx: &mut VisualTestContext, name: &str) -> String {
    let path = path(name);
    cx.update(|_, cx| shell.read(cx).read_note(&path, cx).unwrap())
}

#[gpui_kit::test]
fn a_running_task_timer_shows_in_the_status_bar(cx: &mut TestAppContext) {
    let (_vault, shell, cx) = open(
        cx,
        &[(
            "a.md",
            "- [ ] Escrever
",
        )],
    );
    open_note(&shell, cx, "a.md");
    assert!(cx.debug_bounds("status-indicators").is_none());

    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_view(TASKS_VIEW, window, cx));
    });
    settle(cx);
    // Começa a contar o tempo da tarefa; a nota volta a ser a aba ativa.
    keys(cx, "down s");
    open_note(&shell, cx, "a.md");

    assert!(cx.debug_bounds("status-indicators").is_some());
}

/// Marca a primeira tarefa pelo painel e volta para a nota.
fn toggle_from_the_panel(
    shell: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    mode: Option<NoteMode>,
) {
    open_note(shell, cx, "a.md");
    if let Some(mode) = mode {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.set_mode(mode, window, cx));
        });
        settle(cx);
    }
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_view(TASKS_VIEW, window, cx));
    });
    settle(cx);
    keys(cx, "down space");
    open_note(shell, cx, "a.md");
}

const NOTE: &str = "# Casa\r\n\r\n- [ ] Regar [due:: 2026-03-12]\r\n\r\nfim\r\n";

#[gpui_kit::test]
fn a_task_toggled_in_the_panel_is_undone_in_the_note(cx: &mut TestAppContext) {
    let (vault, shell, cx) = open(cx, &[("a.md", NOTE)]);
    toggle_from_the_panel(&shell, cx, None);
    let toggled = text(&shell, cx, "a.md");
    assert!(toggled.contains("- [x] Regar"), "{toggled:?}");
    assert_eq!(
        std::fs::read_to_string(vault.path().join("a.md")).unwrap(),
        toggled
    );

    keys(cx, "ctrl-z");
    assert_eq!(text(&shell, cx, "a.md"), NOTE);

    keys(cx, "ctrl-y");
    assert_eq!(text(&shell, cx, "a.md"), toggled);
}

#[gpui_kit::test]
fn the_toggle_keeps_the_reading_mode_and_can_still_be_undone(cx: &mut TestAppContext) {
    let (_vault, shell, cx) = open(cx, &[("a.md", NOTE)]);
    toggle_from_the_panel(&shell, cx, Some(NoteMode::Reading));
    assert!(text(&shell, cx, "a.md").contains("- [x] Regar"));

    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.set_mode(NoteMode::Source, window, cx));
    });
    settle(cx);
    keys(cx, "ctrl-z");
    assert_eq!(text(&shell, cx, "a.md"), NOTE);
}

#[gpui_kit::test]
fn the_toggle_leaves_the_cursor_and_earlier_typing_alone(cx: &mut TestAppContext) {
    let (_vault, shell, cx) = open(cx, &[("a.md", NOTE)]);
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-end");
    cx.simulate_input("antes");
    settle(cx);
    toggle_from_the_panel(&shell, cx, None);

    // O que se digita depois continua onde o cursor estava.
    cx.simulate_input("!");
    settle(cx);
    let typed = text(&shell, cx, "a.md");
    assert!(typed.ends_with("fim\r\nantes!"), "{typed:?}");

    // Três passos separados: a exclamação, a marcação e o que veio antes.
    keys(cx, "ctrl-z");
    assert!(text(&shell, cx, "a.md").ends_with("fim\r\nantes"));
    assert!(text(&shell, cx, "a.md").contains("- [x] Regar"));
    keys(cx, "ctrl-z");
    assert!(text(&shell, cx, "a.md").contains("- [ ] Regar"));
    assert!(text(&shell, cx, "a.md").ends_with("antes"));
    keys(cx, "ctrl-z");
    assert_eq!(text(&shell, cx, "a.md"), NOTE);
}

#[gpui_kit::test]
fn the_events_folder_of_the_vault_receives_new_alarms(cx: &mut TestAppContext) {
    let (vault, shell, cx) = open(cx, &[]);
    let store = cx.update(|_, cx| shell.read(cx).store().clone());
    assert_eq!(
        cx.update(|_, cx| store.read(cx).config().events_folder().to_owned()),
        "Eventos"
    );
    cx.update(|_, cx| {
        store.update(cx, |store, cx| {
            store.update_config(|config| config.set_events_folder("Agenda".into()), cx);
        });
    });

    let created = cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let at = date(2026, 3, 13).at(8, 30, 0, 0);
            views::alarms::create_alarm(shell, "Chá", at, window, cx).unwrap()
        })
    });
    settle(cx);

    assert_eq!(created.as_str(), "Agenda/Chá.md");
    assert!(vault.path().join("Agenda/Chá.md").is_file());
}
