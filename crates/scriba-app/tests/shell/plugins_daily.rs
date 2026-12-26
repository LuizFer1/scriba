//! O que fica na janela quando o plugin Diárias e modelos está desligado.

use scriba_app::settings_page::SettingsView;
use scriba_app::single_instance::{Action, External};

use super::plugins::turn;
use super::settings_search::{open_plugins, search, settings_state};
use super::*;

#[gpui_kit::test]
fn the_empty_workspace_does_not_offer_the_daily_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    assert!(cx.debug_bounds("empty-daily").is_some());

    turn(cx, "daily", false);
    assert!(cx.debug_bounds("empty-daily").is_none());
    assert!(cx.debug_bounds("empty-new").is_some());

    turn(cx, "daily", true);
    assert!(cx.debug_bounds("empty-daily").is_some());
}

#[gpui_kit::test]
fn an_outside_task_without_a_note_is_refused_without_daily_notes(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    turn(cx, "daily", false);

    let task = |note: Option<&str>, from_link| External {
        vault: dir.path().to_owned(),
        action: Action::Task {
            text: "x".to_owned(),
            note: note.map(str::to_owned),
            due: None,
        },
        from_link,
    };
    for from_link in [false, true] {
        let external = task(None, from_link);
        let shown = cx.update(|window, cx| window.notifications(cx).len());
        on_shell(&shell, cx, |shell, window, cx| {
            shell.run_external(external, window, cx)
        });
        assert!(cx.update(|window, cx| window.notifications(cx).len()) > shown);
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        assert_eq!(content(&dir, "a.md"), "");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    // O mesmo pedido com a nota grava: a recusa era só pela falta dela.
    let external = task(Some("a"), false);
    on_shell(&shell, cx, |shell, window, cx| {
        shell.run_external(external, window, cx)
    });
    assert!(content(&dir, "a.md").contains("- [ ] x"));
}

/// Onde a busca acha a pasta de eventos: na página das Diárias, fora dela, ou em
/// nenhuma.
#[derive(Debug, PartialEq)]
enum EventsFolder {
    DailyPage,
    AnotherPage,
    Nowhere,
}

fn events_folder(settings: &Entity<SettingsView>, cx: &mut VisualTestContext) -> EventsFolder {
    search(settings, cx, "Pasta de eventos");
    if cx.update(|_, cx| settings.read(cx).shown_page(cx).is_none()) {
        return EventsFolder::Nowhere;
    }
    // O aviso de escopo é da página das Diárias.
    match cx.debug_bounds("settings-vault-scope") {
        Some(_) => EventsFolder::DailyPage,
        None => EventsFolder::AnotherPage,
    }
}

/// A opção é do Calendário e dos Timers, não das Diárias.
#[gpui_kit::test]
fn the_events_folder_stays_while_calendar_or_timers_use_it(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let settings = settings_state(&shell, cx);
    assert_eq!(events_folder(&settings, cx), EventsFolder::DailyPage);

    turn(cx, "daily", false);
    assert_eq!(events_folder(&settings, cx), EventsFolder::AnotherPage);
    turn(cx, "calendar", false);
    assert_eq!(events_folder(&settings, cx), EventsFolder::AnotherPage);
    turn(cx, "calendar", true);
    turn(cx, "timers", false);
    assert_eq!(events_folder(&settings, cx), EventsFolder::AnotherPage);

    turn(cx, "calendar", false);
    assert_eq!(events_folder(&settings, cx), EventsFolder::Nowhere);
    turn(cx, "daily", true);
    assert_eq!(events_folder(&settings, cx), EventsFolder::Nowhere);
    turn(cx, "timers", true);
    assert_eq!(events_folder(&settings, cx), EventsFolder::DailyPage);
}

/// O menu perde a página das Diárias, que vem antes: a escolhida continua.
#[gpui_kit::test]
fn the_settings_page_in_view_stays_when_daily_notes_leave(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    assert!(cx.debug_bounds("plugins-filter").is_some());

    turn(cx, "daily", false);
    assert!(cx.debug_bounds("plugins-filter").is_some());

    turn(cx, "daily", true);
    assert!(cx.debug_bounds("plugins-filter").is_some());
}
