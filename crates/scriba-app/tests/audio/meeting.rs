//! Gravar uma reunião pelo app: o microfone num canal, o som do computador no
//! outro, e o que se diz quando um dos dois falha.

use gpui_kit::{App, TestAppContext};
use scriba_app::app;
use scriba_plugin_audio::testing::OUTPUT_ID;
use scriba_plugin_audio::{duration, flac};
use scriba_shell::testing::*;

use super::leaving::crashed_with;
use super::record::{NOTE, Recording, flacs, rig, settings_row};
use super::wav;

/// Começa uma reunião e grava os dois por `seconds`.
fn start(recording: &mut Recording, seconds: f32) {
    recording.command("cmd.audio_record_meeting");
    recording.rig.shows("status-recording");
    recording.playing.play_with(&recording.feed, 0, seconds);
}

fn stop(recording: &mut Recording) -> String {
    recording.rig.click("recording-stop");
    recording.saved_as("Reunião ")
}

#[gpui_kit::test]
fn a_meeting_enters_the_note_with_its_own_name(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    start(&mut recording, 1.5);
    recording.rig.shows("recording-time-00:01");
    let embed = stop(&mut recording);
    let text = format!("# Nota\n\num\n\n{embed}\n\ndois\n");
    assert_eq!(recording.on_disk(), text);
    // Reunião AAAA-MM-DD HH.mm
    let shape: String = embed
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect();
    assert_eq!(shape, "![[Reunião 0000-00-00 00.00.flac]]");

    let file = flacs(recording.rig.dir.path()).remove(0);
    assert!(flac::is_meeting(&file));
    let length = duration(&file).unwrap().as_secs_f32();
    assert!((length - 1.5).abs() < 0.01, "{length}");
    assert_eq!(recording.playing.asked(), None, "a saída do sistema");
}

#[gpui_kit::test]
fn the_output_picked_in_settings_is_the_one_heard(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let shell = recording.rig.shell.clone();
    settings_row(&mut recording, "som do computador");
    recording.rig.click("audio-output");
    // "Padrão do sistema" e, abaixo, o que a entrada lista.
    for key in ["down", "down", "enter"] {
        keys(recording.rig.cx, key);
    }
    let audio = |cx: &App| app::settings(cx).audio.clone();
    let chosen = recording.rig.cx.update(|_, cx| audio(cx));
    let output = chosen.output.map(|output| output.id);
    assert_eq!(output.as_deref(), Some(OUTPUT_ID));
    assert_eq!(chosen.microphone, None);

    open_note(&shell, recording.rig.cx, "a.md");
    start(&mut recording, 0.5);
    assert_eq!(recording.playing.asked().as_deref(), Some(OUTPUT_ID));
    assert_eq!(recording.feed.asked(), None);
}

#[gpui_kit::test]
fn only_one_recording_at_a_time(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    // Gravando um áudio, o comando da reunião para o que está em andamento.
    recording.command("cmd.audio_record_meeting");
    let embed = recording.saved();
    assert!(recording.on_disk().contains(&embed));
    assert!(!flac::is_meeting(&flacs(recording.rig.dir.path())[0]));
}

#[gpui_kit::test]
fn a_meeting_left_behind_is_recovered_as_a_meeting(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let mut sound = wav(2);
    // Dois canais, no cabeçalho do WAV.
    sound[22] = 2;
    crashed_with(&mut recording, None, &sound);
    recording.rig.click("recording-recover");
    let embed = recording.saved_as("Reunião ");
    assert_eq!(recording.on_disk(), format!("{NOTE}\n{embed}\n\n"));
    let file = flacs(recording.rig.dir.path()).remove(0);
    assert!(flac::is_meeting(&file));
    assert_eq!(duration(&file).unwrap().as_secs_f32(), 1.);
}
