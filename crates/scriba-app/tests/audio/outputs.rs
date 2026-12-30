//! O que o app diz quando não chega som do computador numa reunião, e o botão
//! que passa a ouvir todas as saídas.

use gpui_kit::{App, SystemNotification, SystemNotificationResponse, TestAppContext};
use scriba_app::app;
use scriba_plugin_audio::testing::{Playing, RATE, microphone_at, sound};
use scriba_plugin_audio::{ALL_OUTPUTS, duration};
use scriba_shell::testing::*;

use super::record::{NOTE, Recording, flacs, notices, rig_hearing, settings_row};

const NOTICE: &str = "audio-computer-warning";
const BUTTON: &str = "hear-all-outputs";
const HEADSET: &str = "wasapi:headset";
/// Quadros por segundo do microfone: os do arquivo, para não os converter.
const OWN_RATE: usize = 16_000;

fn rig<'a>(cx: &'a mut TestAppContext) -> Recording<'a> {
    rig_hearing(cx, NOTE, microphone_at(OWN_RATE as u32))
}

/// Uma reunião em que a saída do sistema fica muda por um minuto, com um fone
/// ligado além dela.
fn quiet_meeting(recording: &mut Recording) -> Playing {
    let headset = recording.playing.plug(HEADSET, "Fone Bluetooth");
    recording.command("cmd.audio_record_meeting");
    recording.rig.shows("status-recording");
    listen(recording, 61, None);
    recording.rig.shows(NOTICE);
    headset
}

/// Passam `seconds`, com `output` tocando.
fn listen(recording: &mut Recording, seconds: usize, output: Option<&Playing>) {
    let second = RATE as usize;
    for at in 0..seconds {
        if let Some(output) = output {
            output.push(sound(1_000., at * second, second));
        }
        // O ruído da sala, sem ninguém falar.
        recording.feed.push(vec![0.001; 2 * OWN_RATE]);
    }
    settle(recording.rig.cx);
}

/// As notificações do sistema que ainda estão na tela.
pub(super) fn delivered(recording: &Recording) -> Vec<SystemNotification> {
    recording.rig.cx.cx.delivered_system_notifications()
}

fn answer(recording: &mut Recording, action: Option<&'static str>) {
    let tag = delivered(recording)[0].tag.clone();
    let action_id = action.map(Into::into);
    let response = SystemNotificationResponse { tag, action_id };
    recording
        .rig
        .cx
        .cx
        .simulate_system_notification_response(response);
    settle(recording.rig.cx);
}

#[gpui_kit::test]
fn a_quiet_meeting_offers_to_hear_every_output(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let headset = quiet_meeting(&mut recording);
    // Quem está na reunião está em outra janela.
    let shown = delivered(&recording);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, "Nenhum som do computador");
    assert_eq!(shown[0].actions[0].label, "Gravar todas");

    recording.rig.click(BUTTON);
    recording.rig.leaves(NOTICE);
    assert_eq!(delivered(&recording), []);
    listen(&mut recording, 2, Some(&headset));
    assert_eq!(recording.playing.asked().as_deref(), Some(HEADSET));
    recording.rig.click("recording-stop");
    recording.saved_as("Reunião ");
    // Entrou na nota, sem o aviso de que faltou o som do computador.
    recording.rig.shows("audio-saved");
    let file = flacs(recording.rig.dir.path()).remove(0);
    let length = duration(&file).unwrap().as_secs_f32();
    assert!((length - 63.).abs() < 0.01, "{length}");
}

#[gpui_kit::test]
fn the_button_outside_the_app_does_the_same(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let headset = quiet_meeting(&mut recording);
    // Clicar no aviso só mostra o Scriba, onde está o mesmo botão.
    answer(&mut recording, None);
    recording.rig.shows(BUTTON);
    answer(&mut recording, Some(BUTTON));
    recording.rig.leaves(NOTICE);
    assert_eq!(delivered(&recording), []);
    listen(&mut recording, 1, Some(&headset));
    assert_eq!(recording.playing.asked().as_deref(), Some(HEADSET));
}

#[gpui_kit::test]
fn the_notice_leaves_when_the_sound_comes(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    quiet_meeting(&mut recording);
    let default = recording.playing.clone();
    listen(&mut recording, 11, Some(&default));
    recording.rig.leaves(NOTICE);
    assert_eq!(delivered(&recording), []);
}

#[gpui_kit::test]
fn the_notice_leaves_with_the_recording(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    quiet_meeting(&mut recording);
    recording.rig.click("recording-stop");
    recording.saved_as("Reunião ");
    recording.rig.leaves(BUTTON);
    assert_eq!(delivered(&recording), []);
    // Fica só o do fim, que diz que faltou o som do computador.
    recording.rig.shows(NOTICE);
    assert_eq!(notices(&mut recording.rig), 1);
}

#[gpui_kit::test]
fn a_lost_output_offers_the_others(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let headset = recording.playing.plug(HEADSET, "Fone Bluetooth");
    recording.command("cmd.audio_record_meeting");
    recording.rig.shows("status-recording");
    listen(&mut recording, 1, None);
    recording.playing.unplug();
    listen(&mut recording, 1, None);
    recording.rig.click(BUTTON);
    recording.rig.leaves(NOTICE);
    listen(&mut recording, 1, Some(&headset));
    assert_eq!(recording.playing.asked().as_deref(), Some(HEADSET));
}

#[gpui_kit::test]
fn every_output_can_be_chosen_beforehand(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let shell = recording.rig.shell.clone();
    settings_row(&mut recording, "som do computador");
    recording.rig.click("audio-output");
    // Logo abaixo de "Padrão do sistema".
    for key in ["down", "down", "enter"] {
        keys(recording.rig.cx, key);
    }
    let output = |cx: &App| app::settings(cx).audio.output.clone();
    let chosen = recording.rig.cx.update(|_, cx| output(cx));
    let chosen = chosen.map(|chosen| (chosen.id, chosen.name));
    let all = (ALL_OUTPUTS.to_owned(), "Todas as saídas".to_owned());
    assert_eq!(chosen, Some(all));

    open_note(&shell, recording.rig.cx, "a.md");
    quiet_meeting(&mut recording);
    assert_eq!(recording.playing.asked().as_deref(), Some(HEADSET));
    // Já se ouvem todas: não há o que oferecer.
    assert!(recording.rig.cx.debug_bounds(BUTTON).is_none());
    assert_eq!(delivered(&recording)[0].actions, []);
}
