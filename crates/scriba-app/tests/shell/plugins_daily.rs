//! O que fica na janela quando o plugin Diárias e modelos está desligado.

use scriba_app::single_instance::{Action, External};

use super::plugins::turn;
use super::settings_search::open_plugins;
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

    for from_link in [false, true] {
        let external = External {
            vault: dir.path().to_owned(),
            action: Action::Task {
                text: "x".to_owned(),
                note: None,
                due: None,
            },
            from_link,
        };
        let shown = cx.update(|window, cx| window.notifications(cx).len());
        on_shell(&shell, cx, |shell, window, cx| {
            shell.run_external(external, window, cx)
        });
        assert!(cx.update(|window, cx| window.notifications(cx).len()) > shown);
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        assert_eq!(content(&dir, "a.md"), "");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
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
