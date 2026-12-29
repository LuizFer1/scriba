//! As telas de uma reunião com as vozes separadas: a linha das configurações,
//! a pergunta da primeira vez e o rodapé quando o modelo de vozes não chega.

use std::sync::atomic::Ordering;

use gpui_kit::TestAppContext;
use scriba_app::app;
use scriba_plugin_audio::testing::Dictated;
use scriba_plugin_audio::transcribe::{Event, State};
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
