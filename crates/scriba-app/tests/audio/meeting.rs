//! Gravar uma reunião pelo app: o microfone num canal, o som do computador no
//! outro, o que se diz quando um dos dois falha, e a transcrição com o nome de
//! cada lado.

use std::time::Duration;

use gpui_kit::{App, TestAppContext};
use scriba_app::app;
use scriba_plugin_audio::testing::{OUTPUT_ID, broken_input, microphone};
use scriba_plugin_audio::transcribe::{Event, Failure, Side};
use scriba_plugin_audio::{InputError, duration, flac, install_inputs};
use scriba_shell::testing::*;

use super::leaving::crashed_with;
use super::outputs::delivered;
use super::record::{NOTE, Recording, flacs, notices, rig, settings_row};
use super::transcribe::desk;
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
    // "Padrão do sistema", "Todas as saídas" e, abaixo, o que a entrada lista.
    for key in ["down", "down", "down", "enter"] {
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

#[gpui_kit::test]
fn a_computer_that_does_not_open_starts_nothing(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let folder = recording.pending.path().to_owned();
    let (own, _feed) = microphone();
    let broken = broken_input(InputError::Unplugged);
    recording
        .rig
        .cx
        .update(|_, cx| install_inputs(own, broken, folder.clone(), cx));
    recording.command("cmd.audio_record_meeting");
    recording.rig.shows("audio-computer-warning");
    assert_eq!(notices(&mut recording.rig), 1);
    recording.rig.leaves("status-recording");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    assert_eq!(recording.on_disk(), NOTE);
}

#[gpui_kit::test]
fn an_output_that_goes_away_is_told_and_the_recording_goes_on(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    start(&mut recording, 1.);
    recording.playing.unplug();
    recording.feed.play(0, 1.5);
    recording.rig.shows("audio-computer-warning");
    recording.rig.shows("recording-time-00:02");
    assert!(recording.rig.cx.debug_bounds("show-recording").is_none());
    stop(&mut recording);
    // O outro aviso é o de que entrou na nota.
    recording.rig.shows("audio-saved");
    let file = flacs(recording.rig.dir.path()).remove(0);
    let length = duration(&file).unwrap().as_secs_f32();
    assert!((length - 2.5).abs() < 0.01, "{length}");
}

#[gpui_kit::test]
fn a_meeting_with_no_computer_sound_is_saved_and_told(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    start(&mut recording, 0.);
    recording.feed.play(0, 1.);
    let embed = stop(&mut recording);
    assert!(recording.on_disk().contains(&embed));
    // Um aviso só diz as duas coisas.
    assert_eq!(notices(&mut recording.rig), 1);
    recording.rig.shows("audio-computer-warning");
    recording.rig.shows("show-recording");
}

#[gpui_kit::test]
fn a_microphone_that_goes_away_ends_the_meeting(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    start(&mut recording, 1.);
    recording.feed.fail(InputError::Lost);
    let embed = recording.saved_as("Reunião ");
    assert!(recording.on_disk().contains(&embed));
    assert_eq!(notices(&mut recording.rig), 1);
    recording.rig.shows("audio-warning");
    // Quem está na reunião está em outra janela.
    let outside = delivered(&recording);
    assert_eq!(outside.len(), 1);
    assert_eq!(outside[0].title, "A gravação parou: o microfone sumiu");
    assert_eq!(outside[0].body, "Os 1 s gravados já estão na nota.");
}

#[gpui_kit::test]
fn each_speech_of_a_meeting_has_its_paragraph(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    let total = Duration::from_secs(20);
    typing.say(Event::Loaded(total));
    typing.hears_from(Side::Own, "Conseguiu olhar o relatório?", 1, 3);
    typing.hears_from(Side::Voice(1), "Olhei ontem.", 4, 6);
    // Uma tosse, sem texto, não separa as falas dos outros.
    typing.hears_from(Side::Own, "", 6, 7);
    typing.hears_from(Side::Voice(1), "Falta só a parte de custos.", 4, 9);
    typing.hears_from(Side::Voice(2), "Eu termino.", 9, 10);
    settle(desk.rig.cx);
    let text = "**Eu** (0:01): Conseguiu olhar o relatório?\n\n\
                **Participante 1** (0:04): Olhei ontem. Falta só a parte de custos.\n\n\
                **Participante 2** (0:09): Eu termino.";
    let (_, so_far, percent) = desk.ticket("a.wav").unwrap();
    assert_eq!((so_far.as_str(), percent), (text, 50));

    typing.hears_from(Side::Others, "Certo.", 11, 12);
    typing.say(Event::Text(String::new(), total));
    typing.say(Event::Done);
    assert_eq!(desk.told(), ["a.wav em a.md"]);
    let written = format!("![[a.wav]]\n\n{text}\n\n**Participantes** (0:11): Certo.\n\n![[c.wav]]");
    assert!(desk.on_disk("a.md").contains(&written));
}

#[gpui_kit::test]
fn a_meeting_heard_again_starts_with_the_name(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let first = desk.started(1);
    first.say(Event::Loaded(Duration::from_secs(20)));
    first.hears_from(Side::Own, "Oi.", 2, 3);
    first.say(Event::Failed(Failure::Lost));
    settle(desk.rig.cx);
    desk.change(|queue, audio, cx| queue.retry(audio, cx));
    let second = desk.started(2);
    second.say(Event::Loaded(Duration::from_secs(20)));
    second.hears_from(Side::Own, "Oi, gente.", 2, 5);
    settle(desk.rig.cx);
    assert_eq!(desk.ticket("a.wav").unwrap().1, "**Eu** (0:02): Oi, gente.");
}
