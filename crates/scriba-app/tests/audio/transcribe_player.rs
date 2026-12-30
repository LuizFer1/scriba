//! Transcrever pelo tocador: o botão, o rodapé, a fila, a barra de status, os
//! avisos do fim e as perguntas antes de perder o que já saiu.

use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, px, size};
use scriba_app::commands::shell::run;
use scriba_app::plugins::is_on;
use scriba_app::workspace::note_view::NoteMode;
use scriba_plugin_audio::tell;
use scriba_plugin_audio::testing::Dictated;
use scriba_plugin_audio::transcribe::{Event, Failure, Stage, Tools};
use scriba_shell::testing::*;
use scriba_shell::workspace::switch_plugin;

use super::transcribe::{Desk, bare_with, dictate};

const NOTE: &str = "# Nota\n\n![[a.wav]]\n\n![[c.wav]]\n\nfim\n";

/// Com `a.md` aberta e o Leve pronto.
fn desk<'a>(cx: &'a mut TestAppContext) -> Desk<'a> {
    let mut desk = bare_with(cx, NOTE, tell, |_| {});
    desk.has(0);
    desk
}

/// Transcreve `a.wav` até a metade dos 20 s.
fn halfway(desk: &mut Desk) -> Dictated {
    desk.rig.click("audio-transcribe-a.wav");
    let typing = desk.started(1);
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("Primeira frase.", 10);
    desk.rig.shows("transcribe-text-Transcrevendo… 50%");
    typing
}

fn hidden(desk: &mut Desk, selector: &'static str) -> bool {
    settle(desk.rig.cx);
    desk.rig.cx.debug_bounds(selector).is_none()
}

fn notices(desk: &mut Desk) -> usize {
    settle(desk.rig.cx);
    desk.rig
        .cx
        .update(|window, cx| window.notifications(cx).len())
}

fn active(desk: &mut Desk) -> String {
    let shell = desk.rig.shell.clone();
    let path = shell.read_with(desk.rig.cx, |shell, _| shell.active_path());
    path.expect("nota em foco").to_string()
}

fn command(desk: &mut Desk, id: &'static str) {
    let shell = desk.rig.shell.clone();
    on_shell(&shell, desk.rig.cx, |shell, window, cx| {
        run(shell, id, window, cx);
    });
    settle(desk.rig.cx);
}

#[gpui_kit::test]
fn the_footer_follows_the_transcription_and_leaves_with_it(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.click("audio-transcribe-a.wav");
    let typing = desk.started(1);
    desk.rig.shows("transcribe-text-Preparando…");
    desk.rig.shows("status-transcription-Preparando a.wav-");
    assert!(hidden(&mut desk, "audio-transcribe-a.wav"));
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("Primeira frase.", 10);
    desk.rig.shows("transcribe-text-Transcrevendo… 50%");
    desk.rig
        .shows("status-transcription-Transcrevendo a.wav-50%");

    typing.hears("Segunda.", 20);
    typing.say(Event::Done);
    desk.rig.shows("audio-transcribe-a.wav");
    assert!(hidden(&mut desk, "status-transcription"));
    let text = desk.on_disk("a.md");
    assert!(text.contains("![[a.wav]]\n\nPrimeira frase.\n\nSegunda.\n\n![[c.wav]]"));
    // O texto que entrou à vista já é o aviso.
    assert_eq!(notices(&mut desk), 0);
}

#[gpui_kit::test]
fn the_footer_pushes_the_rest_of_the_note_down(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.shows("audio-stopped-c.wav");
    let before = desk.rig.cx.debug_bounds("audio-stopped-c.wav").unwrap();
    desk.rig.click("audio-transcribe-a.wav");
    desk.rig.shows("transcribe-loading-a.wav");
    let footer = desk
        .rig
        .cx
        .debug_bounds("transcribe-loading-a.wav")
        .unwrap();
    let after = desk.rig.cx.debug_bounds("audio-stopped-c.wav").unwrap();
    assert!(after.top() > before.top());
    assert!(after.top() >= footer.bottom());

    desk.rig.click("transcribe-cancel-a.wav");
    let back = desk.rig.cx.debug_bounds("audio-stopped-c.wav").unwrap();
    assert_eq!(back.top(), before.top());
}

#[gpui_kit::test]
fn the_second_waits_its_turn(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    halfway(&mut desk);
    desk.rig.click("audio-transcribe-c.wav");
    desk.rig.shows("transcribe-text-Na fila, depois de a.wav");
    desk.rig.shows("status-waiting-1");
    desk.rig.click("transcribe-cancel-c.wav");
    assert!(desk.ticket("c.wav").is_none());
    assert!(hidden(&mut desk, "status-waiting-1"));
    assert!(desk.ticket("a.wav").is_some());
}

#[gpui_kit::test]
fn what_came_out_before_cancelling_is_kept_or_discarded(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    desk.rig.click("transcribe-cancel-a.wav");
    assert!(!typing.is_alive());
    desk.rig
        .shows("transcribe-text-Transcrição cancelada em 0:10 de 0:20.");
    assert!(hidden(&mut desk, "status-transcription"));
    desk.rig.click("transcribe-discard-a.wav");
    desk.rig.shows("audio-transcribe-a.wav");
    assert_eq!(desk.on_disk("a.md"), NOTE);

    desk.rig.click("audio-transcribe-a.wav");
    let typing = desk.started(2);
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("Primeira frase.", 10);
    desk.rig.shows("transcribe-hearing-a.wav");
    desk.rig.click("transcribe-cancel-a.wav");
    desk.rig.click("transcribe-keep-a.wav");
    settle(desk.rig.cx);
    let kept = NOTE.replace("![[a.wav]]\n", "![[a.wav]]\n\nPrimeira frase.\n");
    assert_eq!(desk.on_disk("a.md"), kept);
}

#[gpui_kit::test]
fn a_double_click_to_cancel_does_not_discard(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    halfway(&mut desk);
    let cancel = "transcribe-cancel-a.wav";
    let at = desk.rig.cx.debug_bounds(cancel).unwrap().center();
    for click_count in [1, 2] {
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        desk.rig.cx.simulate_event(MouseDownEvent {
            position: at,
            modifiers,
            button,
            click_count,
            first_mouse: false,
        });
        desk.rig.cx.simulate_event(MouseUpEvent {
            position: at,
            modifiers,
            button,
            click_count,
        });
        settle(desk.rig.cx);
    }
    // "Descartar" tomou o lugar de "Cancelar".
    let discard = desk.rig.cx.debug_bounds("transcribe-discard-a.wav");
    assert!(discard.unwrap().contains(&at));
    assert!(desk.ticket("a.wav").is_some());
}

#[gpui_kit::test]
fn a_failure_offers_what_makes_sense_for_it(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    typing.say(Event::Failed(Failure::Lost));
    desk.rig.shows("transcribe-text-Parou em 0:10 de 0:20.");
    desk.rig.shows("transcribe-keep-a.wav");
    desk.rig.click("transcribe-retry-a.wav");
    // O texto da primeira continua ali se a segunda nem começa.
    let typing = desk.started(2);
    typing.say(Event::Failed(Failure::Audio("x".into())));
    desk.rig.shows("transcribe-keep-a.wav");

    // Sem texto nenhum, não há o que pôr na nota.
    desk.rig.click("audio-transcribe-c.wav");
    let typing = desk.started(3);
    typing.say(Event::Failed(Failure::Audio("x".into())));
    desk.rig.shows("transcribe-text-O áudio não pôde ser lido.");
    assert!(hidden(&mut desk, "transcribe-keep-c.wav"));
    desk.rig.click("transcribe-discard-c.wav");
    desk.rig.shows("audio-transcribe-c.wav");
    assert_eq!(desk.on_disk("a.md"), NOTE);
}

#[gpui_kit::test]
fn only_a_note_being_edited_offers_to_transcribe(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.shows("audio-transcribe-a.wav");
    let shell = desk.rig.shell.clone();
    on_shell(&shell, desk.rig.cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Reading, window, cx);
    });
    desk.rig.shows("audio-stopped-a.wav");
    assert!(hidden(&mut desk, "audio-transcribe-a.wav"));
    command(&mut desk, "audio.transcribe");
    assert_eq!(notices(&mut desk), 1);
    assert!(desk.ticket("a.wav").is_none());
}

#[gpui_kit::test]
fn the_command_takes_the_audio_at_the_cursor(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let shell = desk.rig.shell.clone();
    let editor = desk.rig.cx.update(|_, cx| shell.read(cx).active_editor(cx));
    let editor = editor.expect("editor");
    let put = |desk: &mut Desk, at: usize| {
        editor.update(desk.rig.cx, |editor, cx| editor.select(at..at, cx));
        settle(desk.rig.cx);
    };
    put(&mut desk, NOTE.find("fim").unwrap());
    command(&mut desk, "audio.transcribe");
    assert_eq!(notices(&mut desk), 1);

    put(&mut desk, NOTE.find("c.wav").unwrap());
    command(&mut desk, "audio.transcribe");
    let typing = desk.started(1);
    assert_eq!(typing.job.audio, desk.audio("c.wav"));
    // De novo no mesmo áudio, nada muda.
    command(&mut desk, "audio.transcribe");
    dictate(&typing);
    settle(desk.rig.cx);
    assert!(desk.ticket("c.wav").is_none());
    assert_eq!(desk.typist.started().len(), 1);
}

#[gpui_kit::test]
fn the_same_audio_in_two_notes_is_one_transcription(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.click("audio-transcribe-c.wav");
    let typing = desk.started(1);
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    // Nesta nota ele aparece igual, e o texto vai para onde se pediu.
    desk.rig.shows("transcribe-loading-c.wav");
    let before = desk.on_disk("b.md");
    dictate(&typing);
    settle(desk.rig.cx);
    assert_eq!(desk.on_disk("b.md"), before);
    let below = "![[c.wav]]\n\nPrimeira frase.\n\nSegunda.\n\nfim\n";
    assert!(desk.on_disk("a.md").ends_with(below));
}

#[gpui_kit::test]
fn with_another_note_open_a_notice_leads_to_the_text(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    // A barra de status leva de volta ao tocador, com a nota aberta ou não.
    desk.rig.click("status-transcription");
    assert_eq!(active(&mut desk), "a.md");
    desk.rig.shows("transcribe-hearing-a.wav");
    keys(desk.rig.cx, "ctrl-w");
    assert_eq!(active(&mut desk), "b.md");
    desk.rig.click("status-transcription");
    desk.rig.shows("transcribe-hearing-a.wav");
    open_note(&shell, desk.rig.cx, "b.md");

    typing.hears("Segunda.", 20);
    typing.say(Event::Done);
    desk.rig.shows("transcribe-done");
    desk.rig.click("show-transcription");
    assert_eq!(active(&mut desk), "a.md");
    // Ao tocador, com o começo do texto embaixo, e não ao fim dele.
    desk.rig.shows("audio-transcribe-a.wav");
    let editor = desk.rig.cx.update(|_, cx| shell.read(cx).active_editor(cx));
    let cursor = editor
        .unwrap()
        .read_with(desk.rig.cx, |editor, _| editor.cursor());
    let text = desk.text();
    assert!(text[..cursor].ends_with("![[a.wav]]\n"), "{cursor}");
}

#[gpui_kit::test]
fn an_audio_without_speech_is_told_and_the_note_does_not_change(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.click("audio-transcribe-a.wav");
    let typing = desk.started(1);
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("", 20);
    typing.say(Event::Done);
    desk.rig.shows("transcribe-silent");
    assert_eq!(desk.on_disk("a.md"), NOTE);
}

#[gpui_kit::test]
fn the_text_of_a_deleted_note_can_be_copied(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    std::fs::remove_file(desk.rig.dir.path().join("a.md")).unwrap();
    typing.say(Event::Done);
    desk.rig.shows("transcribe-no-note");
    // Só ali o texto existe: o aviso não some sozinho.
    wait(desk.rig.cx, 60);
    rename(&shell, desk.rig.cx, "a.wav", "x.wav", false);
    assert!(desk.ticket("x.wav").is_some());
    desk.rig.click("copy-transcription");
    assert_eq!(copied(&desk.rig.cx.cx).as_deref(), Some("Primeira frase."));
    // Copiado, não há mais o que perder.
    assert!(desk.ticket("x.wav").is_none());
}

fn copied(cx: &TestAppContext) -> Option<String> {
    cx.update(|cx| cx.read_from_clipboard()?.text())
}

#[gpui_kit::test]
fn a_text_that_no_note_received_is_also_at_the_player(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.click("audio-transcribe-c.wav");
    let typing = desk.started(1);
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    std::fs::remove_file(desk.rig.dir.path().join("a.md")).unwrap();
    dictate(&typing);
    desk.rig.shows("transcribe-no-note");
    desk.rig
        .shows("transcribe-text-O texto não entrou na nota.");
    desk.rig.click("transcribe-copy-c.wav");
    let text = "Primeira frase.\n\nSegunda.";
    assert_eq!(copied(&desk.rig.cx.cx).as_deref(), Some(text));
    desk.rig.shows("audio-transcribe-c.wav");
}

#[gpui_kit::test]
fn a_note_that_lost_the_audio_is_named(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    std::fs::write(desk.rig.dir.path().join("a.md"), "sem áudio\n").unwrap();
    typing.say(Event::Done);
    desk.rig.shows("transcribe-refused");
    assert_eq!(desk.on_disk("a.md"), "sem áudio\n");
}

#[gpui_kit::test]
fn a_failure_out_of_sight_is_told_and_leads_to_the_note(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    typing.say(Event::Failed(Failure::Lost));
    desk.rig.shows("transcribe-halted");
    wait(desk.rig.cx, 60);
    desk.rig.click("show-halted");
    assert_eq!(active(&mut desk), "a.md");
    desk.rig.leaves("transcribe-halted");
    // À vista, o rodapé já diz.
    desk.rig.click("transcribe-retry-a.wav");
    desk.started(2).say(Event::Failed(Failure::Lost));
    desk.rig.shows("transcribe-stopped-a.wav");
    assert_eq!(notices(&mut desk), 0);
}

/// Clica sem desenhar depois: a janela pode fechar com o clique.
fn press(desk: &mut Desk, button: &'static str) {
    settle(desk.rig.cx);
    let at = desk.rig.cx.debug_bounds(button).expect(button).center();
    desk.rig.cx.simulate_click(at, Modifiers::default());
    desk.rig.cx.run_until_parked();
}

#[gpui_kit::test]
fn closing_the_window_asks_and_can_keep_the_text(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    let app = desk.rig.cx.cx.clone();
    let closed = || app.update(|cx| cx.windows().is_empty());
    assert!(!desk.rig.cx.simulate_close());
    settle(desk.rig.cx);
    desk.rig.shows("exit-ask");
    press(&mut desk, "plugin-ask-cancel");
    assert!(!closed() && typing.is_alive());

    assert!(!desk.rig.cx.simulate_close());
    press(&mut desk, "plugin-ask-other");
    assert!(closed() && !typing.is_alive());
    let kept = NOTE.replace("![[a.wav]]\n", "![[a.wav]]\n\nPrimeira frase.\n");
    assert_eq!(desk.on_disk("a.md"), kept);
}

#[gpui_kit::test]
fn a_text_the_note_refuses_holds_the_window(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    let app = desk.rig.cx.cx.clone();
    let closed = || app.update(|cx| cx.windows().is_empty());
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    std::fs::remove_file(desk.rig.dir.path().join("a.md")).unwrap();
    assert!(!desk.rig.cx.simulate_close());
    press(&mut desk, "plugin-ask-other");
    settle(desk.rig.cx);
    assert!(!closed() && !typing.is_alive());
    // A mesma resposta de antes agora copia, porque a nota não recebeu.
    press(&mut desk, "plugin-ask-cancel");
    let waiting = desk.ticket("a.wav").map(|(stage, ..)| stage);
    assert_eq!(waiting, Some(Stage::Refused));

    assert!(!desk.rig.cx.simulate_close());
    press(&mut desk, "plugin-ask-other");
    assert!(closed());
    assert_eq!(copied(&app).as_deref(), Some("Primeira frase."));
}

#[gpui_kit::test]
fn a_refused_text_can_be_copied_while_another_audio_is_heard(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    let app = desk.rig.cx.cx.clone();
    let closed = || app.update(|cx| cx.windows().is_empty());
    desk.rig.click("audio-transcribe-c.wav");
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    std::fs::remove_file(desk.rig.dir.path().join("a.md")).unwrap();
    typing.say(Event::Done);
    desk.rig.shows("transcribe-no-note");
    desk.started(2);

    assert!(!desk.rig.cx.simulate_close());
    press(&mut desk, "plugin-ask-other");
    settle(desk.rig.cx);
    assert_eq!(copied(&app).as_deref(), Some("Primeira frase."));
    // Falta a que está sendo ouvida.
    assert!(!closed());
    press(&mut desk, "plugin-ask-ok");
    assert!(closed());
}

#[gpui_kit::test]
fn turning_the_plugin_off_can_keep_the_text(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    desk.rig
        .cx
        .update(|window, cx| switch_plugin("audio", false, window, cx));
    desk.rig.click("plugin-ask-other");
    assert!(!typing.is_alive());
    assert!(!desk.rig.cx.update(|_, cx| is_on(cx, "audio")));
    let kept = NOTE.replace("![[a.wav]]\n", "![[a.wav]]\n\nPrimeira frase.\n");
    assert_eq!(desk.on_disk("a.md"), kept);
}

#[gpui_kit::test]
fn turning_the_plugin_off_asks_too(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let typing = halfway(&mut desk);
    let off = |desk: &mut Desk| {
        desk.rig
            .cx
            .update(|window, cx| switch_plugin("audio", false, window, cx));
        settle(desk.rig.cx);
    };
    off(&mut desk);
    desk.rig.click("plugin-ask-cancel");
    assert!(typing.is_alive());
    off(&mut desk);
    desk.rig.click("plugin-ask-ok");
    assert!(!typing.is_alive());
    assert!(!desk.rig.cx.update(|_, cx| is_on(cx, "audio")));
    assert_eq!(desk.on_disk("a.md"), NOTE);
}

#[gpui_kit::test]
fn in_a_narrow_column_the_button_is_only_the_icon(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.cx.simulate_resize(size(px(1500.), px(900.)));
    desk.rig.shows("audio-transcribe-label-a.wav");
    desk.rig.cx.simulate_resize(size(px(700.), px(900.)));
    desk.rig.until("o rótulo sair", |rig| {
        rig.cx
            .debug_bounds("audio-transcribe-label-a.wav")
            .is_none()
    });
    desk.rig.click("audio-transcribe-a.wav");
    assert_eq!(desk.ticket("a.wav").unwrap().0, Stage::Loading);
}

#[gpui_kit::test]
fn the_command_says_why_a_computer_cannot_transcribe(cx: &mut TestAppContext) {
    let note = "![[a.wav]]\n";
    let mut desk = bare_with(cx, note, tell, |tools: &mut Tools| tools.able = false);
    keys(desk.rig.cx, "ctrl-home");
    command(&mut desk, "audio.transcribe");
    assert_eq!(notices(&mut desk), 1);
    assert!(desk.ticket("a.wav").is_none());
}
