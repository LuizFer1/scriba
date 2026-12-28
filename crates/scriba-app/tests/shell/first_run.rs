//! A escolha de plugins da primeira abertura.

use gpui_kit::{Bounds, Pixels, px, size};
use scriba_app::plugins::{choose, profile};

use super::disabled_file::{click, press_enter};
use super::plugins::rail;
use super::*;

/// Como as configurações nascem numa instalação nova.
fn fresh() -> Settings {
    Settings {
        choose_plugins: true,
        ..pt_br_settings()
    }
}

#[gpui_kit::test]
fn notes_only_turns_ten_on_and_eight_off(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, fresh(), dir.path());
    // O Git usa a rede com o conteúdo das notas: nenhuma das duas o liga.
    let mut full = cx.update(|_, cx| profile(cx, true));
    assert_eq!(full.remove("git"), Some(false));
    assert!(full.values().all(|on| *on));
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
            "audio",
            "backlinks",
            "daily",
            "draw",
            "export",
            "mermaid",
            "outgoing",
            "outline",
            "search",
            "tags"
        ]
    );
    assert_eq!(
        ids(off),
        [
            "agents", "bases", "calendar", "git", "graph", "tasks", "timers", "tracking"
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

/// A janela sem vault de uma instalação nova.
fn first_opening(cx: &mut TestAppContext) -> (Shell, &mut VisualTestContext) {
    launch_with(cx, fresh(), Request::Activate)
}

fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

/// Se a pergunta foi respondida com a escolha de `full`.
fn answered(cx: &mut VisualTestContext, full: bool) -> bool {
    cx.update(|_, cx| {
        let settings = app::settings(cx);
        !settings.choose_plugins && settings.plugins == profile(cx, full)
    })
}

#[gpui_kit::test]
fn the_question_shows_once(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = first_opening(cx);
    assert!(shows(cx, "first-run") && !shows(cx, "welcome"));

    click(cx, "first-run-continue");
    assert!(shows(cx, "welcome") && !shows(cx, "first-run"));
    assert!(answered(cx, true));

    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_external(dir.path(), window, cx)
    });
    run_from_palette(cx, "cmd.vault_close");
    assert!(shows(cx, "welcome") && !shows(cx, "first-run"));
}

#[gpui_kit::test]
fn notes_only_leaves_the_rail_with_notes(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = first_opening(cx);
    click(cx, "first-run-notes");
    click(cx, "first-run-continue");
    assert!(answered(cx, false));

    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_external(dir.path(), window, cx)
    });
    let notes = ["rail-files", "rail-search", "rail-tags", "rail-settings"];
    assert_eq!(rail(cx), notes);
}

#[gpui_kit::test]
fn the_arrows_change_the_choice_and_enter_continues(cx: &mut TestAppContext) {
    let (_shell, cx) = first_opening(cx);
    // Duas setas voltam ao começo; a terceira passa a "Só notas".
    keys(cx, "left right down");
    assert!(cx.update(|_, cx| app::settings(cx).choose_plugins));
    keys(cx, "enter");
    assert!(answered(cx, false));
    assert!(shows(cx, "welcome"));
}

#[gpui_kit::test]
fn tab_goes_through_the_cards_and_the_button(cx: &mut TestAppContext) {
    let (_shell, cx) = first_opening(cx);
    // O foco começa no cartão marcado, o segundo.
    keys(cx, "shift-tab tab tab");
    press_enter(cx);
    assert!(answered(cx, true));
}

#[gpui_kit::test]
fn enter_on_the_other_card_continues_with_it(cx: &mut TestAppContext) {
    let (_shell, cx) = first_opening(cx);
    keys(cx, "shift-tab enter");
    assert!(answered(cx, false));
}

#[gpui_kit::test]
fn a_request_that_fails_does_not_ask_either(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let request = Request::Open(dir.path().join("nada.md"));
    let (_shell, cx) = launch_with(cx, fresh(), request);
    assert!(shows(cx, "welcome") && !shows(cx, "first-run"));
}

#[gpui_kit::test]
fn the_cards_stack_in_a_narrow_window(cx: &mut TestAppContext) {
    let (_shell, cx) = first_opening(cx);
    let cards = |cx: &mut VisualTestContext, width: f32| -> [Bounds<Pixels>; 2] {
        cx.simulate_resize(size(px(width), px(720.)));
        settle(cx);
        ["first-run-notes", "first-run-full"].map(|card| cx.debug_bounds(card).expect(card))
    };
    let [notes, full] = cards(cx, 1100.);
    assert_eq!(notes.top(), full.top());
    assert_eq!(notes.size, full.size);
    // Marcar o outro não muda o lugar nem o tamanho.
    keys(cx, "left");
    assert_eq!(cards(cx, 1100.), [notes, full]);

    let [notes, full] = cards(cx, 640.);
    assert_eq!(notes.left(), full.left());
    assert!(full.top() > notes.bottom(), "{notes:?} {full:?}");
}

/// A tela de um a um, a partir do cartão `card`.
fn one_by_one<'a>(
    card: &'static str,
    cx: &'a mut TestAppContext,
) -> (Shell, &'a mut VisualTestContext) {
    let (shell, cx) = first_opening(cx);
    click(cx, card);
    click(cx, "first-run-one-by-one");
    assert!(shows(cx, "first-run-plugins") && !shows(cx, "first-run"));
    (shell, cx)
}

/// Se nada foi gravado: a pergunta continua sem resposta.
fn unanswered(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| {
        let settings = app::settings(cx);
        settings.choose_plugins && settings.plugins.is_empty()
    })
}

/// O que foi gravado para Tarefas e Tempo por tarefa.
fn saved_task_and_time(cx: &mut VisualTestContext) -> [Option<bool>; 2] {
    cx.update(|_, cx| {
        let saved = &app::settings(cx).plugins;
        ["tasks", "tracking"].map(|id| saved.get(id).copied())
    })
}

#[gpui_kit::test]
fn the_buttons_stay_in_sight_in_a_short_window(cx: &mut TestAppContext) {
    let (_shell, cx) = one_by_one("first-run-full", cx);
    let mut at = |height: f32| {
        cx.simulate_resize(size(px(1100.), px(height)));
        settle(cx);
        let button = cx.debug_bounds("first-run-continue").unwrap();
        assert!(button.bottom() <= px(height), "{height}: {button:?}");
        button.top()
    };
    // Com altura, os botões vêm logo depois da lista, não no pé da janela.
    assert_eq!(at(1400.), at(1000.));
    assert!(at(420.) < at(720.));
}

#[gpui_kit::test]
fn one_by_one_starts_from_the_marked_card_and_only_drafts(cx: &mut TestAppContext) {
    let (_shell, cx) = one_by_one("first-run-notes", cx);
    assert!(shows(cx, "plugins-count-10-18"));
    click(cx, "plugin-switch-graph");
    assert!(shows(cx, "plugins-count-11-18"));
    assert!(unanswered(cx));

    click(cx, "first-run-continue");
    assert!(shows(cx, "welcome") && !shows(cx, "first-run-plugins"));
    let mut expected = cx.update(|_, cx| profile(cx, false));
    expected.insert("graph".to_owned(), true);
    cx.update(|_, cx| {
        let settings = app::settings(cx);
        assert!(!settings.choose_plugins);
        assert_eq!(settings.plugins, expected);
    });
}

#[gpui_kit::test]
fn time_per_task_brings_tasks_in_the_draft(cx: &mut TestAppContext) {
    let (_shell, cx) = one_by_one("first-run-notes", cx);
    click(cx, "plugin-switch-tracking");
    assert!(shows(cx, "plugins-count-12-18"));
    click(cx, "first-run-continue");
    assert_eq!(saved_task_and_time(cx), [Some(true), Some(true)]);
}

#[gpui_kit::test]
fn tasks_take_time_per_task_with_them_in_the_draft(cx: &mut TestAppContext) {
    let (_shell, cx) = one_by_one("first-run-full", cx);
    assert!(shows(cx, "plugins-count-17-18"));
    click(cx, "plugin-switch-tasks");
    // Sem pergunta: nada está em uso.
    assert!(shows(cx, "plugins-count-15-18"));
    click(cx, "first-run-continue");
    assert_eq!(saved_task_and_time(cx), [Some(false), Some(false)]);
}

#[gpui_kit::test]
fn back_leaves_nothing_saved(cx: &mut TestAppContext) {
    let (_shell, cx) = one_by_one("first-run-notes", cx);
    click(cx, "plugin-switch-graph");
    click(cx, "first-run-back");
    assert!(shows(cx, "first-run") && !shows(cx, "first-run-plugins"));
    assert!(unanswered(cx));

    // O rascunho foi embora, e o cartão marcado continua o mesmo.
    click(cx, "first-run-one-by-one");
    assert!(shows(cx, "plugins-count-10-18"));
    keys(cx, "escape");
    assert!(shows(cx, "first-run"));
    assert!(unanswered(cx));
    keys(cx, "enter");
    assert!(answered(cx, false));
}

#[gpui_kit::test]
fn the_switches_are_reached_with_tab(cx: &mut TestAppContext) {
    let (_shell, cx) = one_by_one("first-run-full", cx);
    // O primeiro Tab chega a Busca, o primeiro interruptor.
    keys(cx, "tab");
    press_enter(cx);
    assert!(shows(cx, "plugins-count-16-18"));
    assert!(unanswered(cx));
}
