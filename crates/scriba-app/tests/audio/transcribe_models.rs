//! A seção "Transcrição" das configurações e a escolha do modelo na primeira
//! vez: cada estado de um download, e o que cada botão faz.

use std::sync::atomic::Ordering;

use gpui_kit::{Entity, Modifiers, TestAppContext, px, size};
use scriba_app::app;
use scriba_app::commands::shell::run;
use scriba_app::settings_page::SettingsView;
use scriba_plugin_audio::tell;
use scriba_plugin_audio::transcribe::{DownloadError, State, Tools};
use scriba_shell::testing::*;

use super::transcribe::{Desk, bare_with, dictate};

const NOTE: &str = "# Nota\n\n![[a.wav]]\n\n![[c.wav]]\n\nfim\n";

fn bare<'a>(cx: &'a mut TestAppContext) -> Desk<'a> {
    bare_with(cx, NOTE, tell, |_| {})
}

/// As configurações com a busca por "transcrição", numa janela em que a seção
/// inteira cabe.
fn settings(desk: &mut Desk) -> Entity<SettingsView> {
    let shell = desk.rig.shell.clone();
    desk.rig.cx.simulate_resize(size(px(1280.), px(1400.)));
    on_shell(&shell, desk.rig.cx, |shell, window, cx| {
        run(shell, "settings.open", window, cx);
    });
    let view = desk
        .rig
        .cx
        .update(|window, cx| shell.update(cx, |shell, cx| shell.view("settings", window, cx)));
    let view = view.unwrap().downcast::<SettingsView>().ok().unwrap();
    desk.rig.cx.update(|window, cx| {
        view.update(cx, |view, cx| view.set_query("transcricao", window, cx));
    });
    settle(desk.rig.cx);
    view
}

fn page(cx: &mut TestAppContext) -> Desk<'_> {
    let mut desk = bare(cx);
    settings(&mut desk);
    desk
}

fn chosen(desk: &mut Desk) -> &'static str {
    let library = desk.library.clone();
    desk.rig.cx.update(|_, cx| library.read(cx).chosen(cx).id)
}

fn hidden(desk: &mut Desk, selector: &'static str) -> bool {
    settle(desk.rig.cx);
    desk.rig.cx.debug_bounds(selector).is_none()
}

#[gpui_kit::test]
fn a_download_shows_each_step_and_the_buttons_of_it(cx: &mut TestAppContext) {
    let mut desk = page(cx);
    desk.rig.shows("model-light-missing");
    desk.rig.shows("model-precise-missing");
    assert_eq!(desk.state(&desk.models[0]), State::Missing { received: 0 });

    desk.shelf.allowed.store(2_000_000, Ordering::SeqCst);
    desk.rig.click("model-download-light");
    desk.rig.shows("model-light-downloading");
    desk.rig.shows("model-text-2 de 3 MB · 66%");
    // A barra de status conta o mesmo, e o outro modelo não mudou.
    desk.rig.shows("status-model-Baixando o modelo Leve-66%");
    desk.rig.shows("model-precise-missing");

    desk.rig.click("model-cancel-light");
    desk.rig.shows("model-light-stopped");
    desk.rig.shows("model-text-O download parou em 2 de 3 MB.");
    assert!(hidden(&mut desk, "status-model"));

    desk.shelf.allowed.store(usize::MAX, Ordering::SeqCst);
    desk.rig.click("model-download-light");
    desk.rig.shows("model-light-ready");
    desk.rig.shows("model-text-Pronto para usar · ocupa 3 MB");
}

#[gpui_kit::test]
fn a_download_that_failed_says_why_and_how_to_go_on(cx: &mut TestAppContext) {
    let mut desk = page(cx);
    desk.shelf.allowed.store(2_000_000, Ordering::SeqCst);
    desk.shelf.broken.store(true, Ordering::SeqCst);
    desk.rig.click("model-download-light");
    desk.rig.shows("model-light-failed");
    desk.rig
        .shows("model-text-O download parou em 2 de 3 MB. Confira a internet.");
    // Com a página fechada, quem conta é a barra de status, até a pessoa ver.
    desk.rig
        .shows("status-model-O download do modelo Leve parou-");
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    desk.rig.click("status-model");
    desk.rig.shows("model-light-failed");
    assert!(hidden(&mut desk, "status-model"));

    desk.shelf.broken.store(false, Ordering::SeqCst);
    desk.shelf.allowed.store(usize::MAX, Ordering::SeqCst);
    desk.rig.click("model-download-light");
    desk.rig.shows("model-light-ready");
}

#[gpui_kit::test]
fn without_disk_space_nothing_starts(cx: &mut TestAppContext) {
    let mut desk = bare_with(cx, NOTE, tell, |tools: &mut Tools| {
        tools.store.free = |_| Some(1_000_000);
    });
    settings(&mut desk);
    desk.rig.click("model-download-precise");
    desk.rig.shows("model-precise-no-space");
    let state = desk.state(&desk.models[1]);
    let no_space = |state| matches!(state, State::Failed(DownloadError::NoSpace { .. }));
    assert!(no_space(state), "{state:?}");
    assert!(hidden(&mut desk, "status-model"));
}

#[gpui_kit::test]
fn choosing_does_not_download_and_erasing_moves_to_the_other(cx: &mut TestAppContext) {
    let mut desk = page(cx);
    assert_eq!(chosen(&mut desk), "light");
    desk.rig.click("model-precise");
    assert_eq!(chosen(&mut desk), "precise");
    assert_eq!(desk.state(&desk.models[1]), State::Missing { received: 0 });

    desk.has(0);
    desk.has(1);
    desk.rig.click("model-erase-precise");
    desk.rig.shows("model-precise-missing");
    assert_eq!(chosen(&mut desk), "light");

    // A página do autor abre sem mudar a escolha.
    desk.rig.click("model-page-precise");
    assert_eq!(chosen(&mut desk), "light");
    let opened = desk.rig.cx.cx.opened_url();
    assert_eq!(opened.as_deref(), Some("https://exemplo.invalid"));
}

#[gpui_kit::test]
fn a_model_in_use_is_not_erased(cx: &mut TestAppContext) {
    let mut desk = bare(cx);
    desk.has(0);
    desk.rig.click("audio-transcribe-a.wav");
    let typing = desk.started(1);
    settings(&mut desk);
    desk.rig.click("model-erase-light");
    assert_eq!(desk.state(&desk.models[0]), State::Ready);

    dictate(&typing);
    settle(desk.rig.cx);
    desk.rig.click("model-erase-light");
    assert_eq!(desk.state(&desk.models[0]), State::Missing { received: 0 });
}

#[gpui_kit::test]
fn the_language_and_the_style_are_kept(cx: &mut TestAppContext) {
    let mut desk = page(cx);
    desk.rig.click("transcribe-language");
    // Português é a do app; a terceira da lista é o espanhol.
    for key in ["down", "down", "down", "enter"] {
        keys(desk.rig.cx, key);
    }
    desk.rig.click("transcribe-clean");
    let kept = desk
        .rig
        .cx
        .update(|_, cx| app::settings(cx).audio.transcription.clone());
    assert_eq!(kept.language.as_deref(), Some("es"));
    assert!(kept.clean);
}

#[gpui_kit::test]
fn a_computer_that_cannot_transcribe_says_so_and_offers_nothing(cx: &mut TestAppContext) {
    let mut desk = bare_with(cx, NOTE, tell, |tools: &mut Tools| tools.able = false);
    desk.rig.shows("audio-stopped-a.wav");
    assert!(hidden(&mut desk, "audio-transcribe-a.wav"));
    settings(&mut desk);
    desk.rig.shows("transcribe-unable");
    assert!(hidden(&mut desk, "model-light"));
    assert!(hidden(&mut desk, "transcribe-language"));
}

#[gpui_kit::test]
fn the_first_time_asks_for_a_model_and_then_goes_on_alone(cx: &mut TestAppContext) {
    let mut desk = bare(cx);
    desk.rig.click("audio-transcribe-a.wav");
    desk.rig.shows("transcribe-choose");
    desk.rig.click("transcribe-choose-cancel");
    assert!(!has_dialog(desk.rig.cx));
    assert!(desk.ticket("a.wav").is_none());

    desk.rig.click("audio-transcribe-a.wav");
    desk.rig.click("transcribe-choice-precise");
    // Só a resposta vale como escolha.
    assert_eq!(chosen(&mut desk), "light");
    desk.shelf.allowed.store(2_000_000, Ordering::SeqCst);
    desk.rig.click("transcribe-choose-ok");
    assert!(!has_dialog(desk.rig.cx));
    assert_eq!(chosen(&mut desk), "precise");
    desk.rig
        .shows("transcribe-text-Baixando o modelo Preciso… 40%");
    desk.shelf.allowed.store(usize::MAX, Ordering::SeqCst);
    dictate(&desk.started(1));
    desk.rig.shows("audio-transcribe-a.wav");
    assert!(desk.on_disk("a.md").contains("Primeira frase."));
}

#[gpui_kit::test]
fn the_arrows_choose_and_enter_answers(cx: &mut TestAppContext) {
    let mut desk = bare(cx);
    desk.has(1);
    desk.rig.click("audio-transcribe-a.wav");
    desk.rig.click("transcribe-choice-light");
    keys(desk.rig.cx, "down");
    let at = desk.rig.cx.debug_bounds("transcribe-choose-ok").unwrap();
    desk.rig
        .cx
        .simulate_click(at.center(), Modifiers::default());
    // O Preciso já está no computador: começa sem baixar nada.
    let typing = desk.started(1);
    let precise = &desk.models[1];
    let library = desk.library.clone();
    let file = desk.rig.cx.update(|_, cx| library.read(cx).file(precise));
    assert_eq!(Some(typing.job.model), file);
}

#[gpui_kit::test]
fn a_model_that_may_not_fit_in_memory_asks(cx: &mut TestAppContext) {
    let mut desk = bare_with(cx, NOTE, tell, |tools: &mut Tools| {
        tools.free_memory = || Some(100_000_000);
    });
    desk.has(0);
    desk.rig.click("audio-transcribe-a.wav");
    desk.rig.shows("transcribe-memory");
    // Não há modelo mais leve que este.
    assert!(hidden(&mut desk, "transcribe-memory-lighter"));
    desk.rig.click("transcribe-memory-cancel");
    assert!(desk.ticket("a.wav").is_none());

    desk.rig.click("audio-transcribe-a.wav");
    desk.rig.click("transcribe-memory-ok");
    desk.started(1);
    // Com uma em andamento, a memória livre já conta com ela.
    desk.rig.click("audio-transcribe-c.wav");
    assert!(!has_dialog(desk.rig.cx));
    assert!(desk.ticket("c.wav").is_some());
}

#[gpui_kit::test]
fn the_lighter_model_answers_the_lack_of_memory_once(cx: &mut TestAppContext) {
    let mut desk = bare_with(cx, NOTE, tell, |tools: &mut Tools| {
        tools.free_memory = || Some(1_100_000_000);
        let [light, precise] = scriba_plugin_audio::testing::models();
        let heavy = scriba_plugin_audio::transcribe::Model {
            memory: 1_810_000_000,
            ..copy(precise)
        };
        tools.models = Box::leak(Box::new([copy(light), heavy]));
    });
    desk.has(0);
    desk.has(1);
    let precise = &desk.models[1];
    desk.rig
        .cx
        .update(|_, cx| scriba_plugin_audio::transcribe::choose(precise, cx));
    desk.rig.click("audio-transcribe-a.wav");
    desk.rig.click("transcribe-memory-lighter");
    let typing = desk.started(1);
    let light = &desk.models[0];
    let library = desk.library.clone();
    let file = desk.rig.cx.update(|_, cx| library.read(cx).file(light));
    assert_eq!(Some(typing.job.model), file);
    // Vale só para este pedido.
    assert_eq!(chosen(&mut desk), "precise");
}

fn copy(model: &scriba_plugin_audio::transcribe::Model) -> scriba_plugin_audio::transcribe::Model {
    scriba_plugin_audio::transcribe::Model { ..*model }
}
