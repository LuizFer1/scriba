//! A escolha de plugins da primeira abertura.

use scriba_app::plugins::{choose, profile};

use super::*;

/// Como as configurações nascem numa instalação nova.
fn fresh() -> Settings {
    Settings {
        choose_plugins: true,
        ..pt_br_settings()
    }
}

#[gpui_kit::test]
fn notes_only_turns_seven_on_and_seven_off(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, fresh(), dir.path());
    assert!(cx.update(|_, cx| profile(cx, true).values().all(|on| *on)));
    cx.update(|_, cx| {
        let notes = profile(cx, false);
        choose(cx, &notes);
    });
    // Nos testes a janela não grava: o arquivo é escrito e relido aqui.
    let file = tempfile::tempdir().unwrap();
    cx.update(|_, cx| app::settings(cx).save(file.path()))
        .unwrap();
    let saved = Settings::load(file.path());
    assert!(!saved.choose_plugins);
    let (on, off): (Vec<_>, Vec<_>) = saved.plugins.into_iter().partition(|(_, on)| *on);
    let ids =
        |half: Vec<(String, bool)>| -> Vec<String> { half.into_iter().map(|(id, _)| id).collect() };
    assert_eq!(
        ids(on),
        [
            "backlinks",
            "daily",
            "export",
            "outgoing",
            "outline",
            "search",
            "tags"
        ]
    );
    assert_eq!(
        ids(off),
        [
            "agents", "bases", "calendar", "graph", "tasks", "timers", "tracking"
        ]
    );
}

#[gpui_kit::test]
fn a_file_asked_for_on_the_first_opening_leaves_the_choice_for_later(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let request = Request::Open(dir.path().join("a.md"));
    let (shell, cx) = launch_with(cx, fresh(), request);
    assert_eq!(active(&shell, cx).as_deref(), Some("a.md"));
    assert!(cx.update(|_, cx| app::settings(cx).choose_plugins));
}
