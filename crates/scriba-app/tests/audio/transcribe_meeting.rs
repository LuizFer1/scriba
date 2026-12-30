//! As telas de uma reunião com as vozes separadas: a linha das configurações,
//! a pergunta da primeira vez e o rodapé quando o modelo de vozes não chega.

use std::sync::atomic::Ordering;
use std::time::Duration;

use gpui_kit::TestAppContext;
use scriba_app::app;
use scriba_plugin_audio::testing::Dictated;
use scriba_plugin_audio::transcribe::{Event, Side, State};
use scriba_plugin_audio::{flac, tell};
use scriba_shell::testing::*;

use super::transcribe::{Desk, NOTE, bare_with};
use super::transcribe_models::{hidden, settings};
use super::wav_of;

/// Com `a.md` aberta, o Leve pronto e `c.wav` gravado como reunião: o que conta
/// é a marca, e não o nome.
pub(super) fn meeting<'a>(cx: &'a mut TestAppContext) -> Desk<'a> {
    let mut desk = bare_with(cx, NOTE, tell, |_| {});
    desk.has(0);
    let folder = tempfile::tempdir().unwrap();
    let wav = folder.path().join("m.wav");
    std::fs::write(&wav, wav_of(20, 2)).unwrap();
    flac::encode(&wav, &desk.rig.file("c.wav")).unwrap();
    desk
}

/// A resposta guardada sobre separar.
fn separate(desk: &mut Desk) -> Option<bool> {
    let kept = |cx: &mut gpui_kit::App| app::settings(cx).audio.transcription.separate;
    desk.rig.cx.update(|_, cx| kept(cx))
}

fn finish(desk: &mut Desk, typing: &Dictated) {
    typing.say(Event::Done);
    settle(desk.rig.cx);
}

#[gpui_kit::test]
fn the_first_meeting_asks_once_and_keeps_the_answer(cx: &mut TestAppContext) {
    let mut desk = meeting(cx);
    // O que não é reunião não pergunta.
    desk.rig.click("audio-transcribe-a.wav");
    let plain = desk.started(1);
    assert_eq!(plain.job.voices, None);
    finish(&mut desk, &plain);

    desk.rig.click("audio-transcribe-c.wav");
    desk.rig.shows("transcribe-voices");
    desk.rig.click("transcribe-voices-cancel");
    desk.rig.leaves("transcribe-voices");
    assert_eq!(separate(&mut desk), None);
    assert!(desk.ticket("c.wav").is_none());

    desk.rig.click("audio-transcribe-c.wav");
    desk.rig.click("transcribe-voices-ok");
    assert_eq!(separate(&mut desk), Some(true));
    let split = desk.started(2);
    assert!(split.job.voices.is_some());
    finish(&mut desk, &split);

    desk.rig.click("audio-transcribe-c.wav");
    assert!(desk.started(3).job.voices.is_some());
    assert!(!has_dialog(desk.rig.cx));
}

#[gpui_kit::test]
fn a_meeting_can_be_left_unseparated(cx: &mut TestAppContext) {
    let mut desk = meeting(cx);
    desk.rig.click("audio-transcribe-c.wav");
    desk.rig.click("transcribe-voices-without");
    assert_eq!(separate(&mut desk), Some(false));
    let typing = desk.started(1);
    assert_eq!(typing.job.voices, None);
    finish(&mut desk, &typing);
    let voices = desk.voices();
    assert_eq!(desk.state(voices), State::Missing { received: 0 });

    desk.rig.click("audio-transcribe-c.wav");
    assert_eq!(desk.started(2).job.voices, None);
    assert!(!has_dialog(desk.rig.cx));
}

#[gpui_kit::test]
fn the_footer_offers_to_go_on_without_the_voices(cx: &mut TestAppContext) {
    let mut desk = meeting(cx);
    desk.shelf.allowed.store(1_000_000, Ordering::SeqCst);
    desk.shelf.broken.store(true, Ordering::SeqCst);
    desk.rig.click("audio-transcribe-c.wav");
    desk.rig.click("transcribe-voices-ok");
    desk.rig.shows("transcribe-no-model-c.wav");
    desk.rig.shows("transcribe-fetch-c.wav");
    desk.rig.click("transcribe-without-c.wav");
    assert_eq!(desk.started(1).job.voices, None);
    // Vale só para esta.
    assert_eq!(separate(&mut desk), Some(true));
}

#[gpui_kit::test]
fn downloading_the_voices_turns_the_separation_on(cx: &mut TestAppContext) {
    let mut desk = meeting(cx);
    settings(&mut desk);
    desk.rig.shows("model-voices-missing");
    assert!(hidden(&mut desk, "transcribe-separate"));

    desk.shelf.allowed.store(1_000_000, Ordering::SeqCst);
    desk.rig.click("model-download-voices");
    desk.rig.shows("model-voices-downloading");
    assert_eq!(separate(&mut desk), Some(true));
    // Quem desiste do modelo desiste de separar.
    desk.rig.click("model-cancel-voices");
    desk.rig.shows("model-voices-stopped");
    assert_eq!(separate(&mut desk), Some(false));

    desk.shelf.allowed.store(usize::MAX, Ordering::SeqCst);
    desk.rig.click("model-download-voices");
    desk.rig.shows("model-voices-ready");
    assert_eq!(separate(&mut desk), Some(true));

    // Desligar não apaga o modelo.
    desk.rig.click("transcribe-separate");
    assert_eq!(separate(&mut desk), Some(false));
    desk.rig.shows("model-voices-ready");
    desk.rig.click("transcribe-separate");
    assert_eq!(separate(&mut desk), Some(true));

    desk.rig.click("model-erase-voices");
    desk.rig.shows("model-voices-missing");
    assert_eq!(separate(&mut desk), Some(false));
}

/// Pede a transcrição da reunião, já com a resposta de separar.
fn split(desk: &mut Desk) -> Dictated {
    desk.rig.click("audio-transcribe-c.wav");
    desk.rig.click("transcribe-voices-ok");
    let typing = desk.started(1);
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing
}

fn talk(typing: &Dictated) {
    typing.hears_from(Side::Own, "Oi.", 0, 2);
    typing.hears_from(Side::Voice(1), "Tudo bem?", 3, 9);
    typing.hears_from(Side::Voice(2), "Tudo.", 10, 20);
    typing.say(Event::Done);
}

#[gpui_kit::test]
fn the_end_offers_to_name_who_spoke(cx: &mut TestAppContext) {
    let mut desk = meeting(cx);
    let typing = split(&mut desk);
    talk(&typing);
    desk.rig
        .shows("transcribe-voices-done-2 participantes separados");
    desk.rig.shows("audio-speakers-c.wav");
    // Com outra nota aberta no meio-tempo, volta para a da reunião.
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    desk.rig.click("name-speakers");
    desk.rig.shows("speakers");
    desk.rig.shows("speakers-count-2-1 fala");
    type_text(desk.rig.cx, "Ana");
    desk.rig.press("enter");
    assert!(desk.on_disk("a.md").contains("**Ana** (0:03): Tudo bem?"));
}

#[gpui_kit::test]
fn with_another_note_open_the_notice_counts_the_participants(cx: &mut TestAppContext) {
    let mut desk = meeting(cx);
    let typing = split(&mut desk);
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    talk(&typing);
    desk.rig
        .shows("transcribe-done-20 s de áudio · 2 participantes");
}

#[gpui_kit::test]
fn a_separation_that_failed_is_told(cx: &mut TestAppContext) {
    let mut desk = meeting(cx);
    let typing = split(&mut desk);
    typing.say(Event::Unseparated);
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears_from(Side::Others, "Tudo bem?", 3, 20);
    typing.say(Event::Done);
    desk.rig.shows("transcribe-unseparated");
    assert!(desk.on_disk("a.md").contains("**Participantes** (0:03)"));
    assert!(hidden(&mut desk, "name-speakers"));
}
