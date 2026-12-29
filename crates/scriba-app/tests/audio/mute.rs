//! O que o app diz de um microfone que não dá som nenhum, durante a gravação e
//! no fim dela.

use gpui_kit::{SystemNotificationResponse, TestAppContext};
use scriba_plugin_audio::testing::{Feed, RATE, microphone_at, sound};
use scriba_shell::testing::*;

use super::outputs::delivered;
use super::record::{NOTE, Recording, notices, rig_hearing};

const MUTE: &str = "audio-mute";
const COMPUTER: &str = "audio-computer-warning";
/// Quadros por segundo do microfone: os do arquivo, para não os converter.
const OWN_RATE: usize = 16_000;

fn rig<'a>(cx: &'a mut TestAppContext) -> Recording<'a> {
    rig_hearing(cx, NOTE, microphone_at(OWN_RATE as u32))
}

fn hear(feed: &Feed, level: f32) {
    feed.push(vec![level; 2 * OWN_RATE]);
}

/// Começa por `command` e passa `seconds` com o microfone mudo; o computador
/// toca se `playing`.
fn listen(recording: &mut Recording, command: &str, seconds: usize, playing: bool) {
    recording.command(command);
    recording.rig.shows("status-recording");
    let second = RATE as usize;
    for at in 0..seconds {
        if playing {
            recording.playing.push(sound(1_000., at * second, second));
        }
        hear(&recording.feed, 0.);
    }
    settle(recording.rig.cx);
}

fn stop(recording: &mut Recording, prefix: &str) {
    recording.rig.click("recording-stop");
    recording.saved_as(prefix);
}

#[gpui_kit::test]
fn a_mute_microphone_is_told_until_it_sounds(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    listen(&mut recording, "cmd.audio_record_meeting", 61, true);
    recording.rig.shows(MUTE);
    let shown = delivered(&recording);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, "Nenhum som do microfone");
    assert!(
        shown[0]
            .body
            .ends_with("O som do computador está sendo gravado.")
    );

    hear(&recording.feed, 0.05);
    recording.rig.leaves(MUTE);
    assert_eq!(delivered(&recording), []);
    stop(&mut recording, "Reunião ");
    recording.rig.shows("audio-saved");
}

#[cfg(windows)]
#[gpui_kit::test]
fn the_notice_leads_to_the_sound_settings(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    listen(&mut recording, "cmd.audio_record_meeting", 61, true);
    recording.rig.click("open-sound-settings");
    let opened = recording.rig.cx.cx.opened_url();
    assert_eq!(opened.as_deref(), Some("ms-settings:sound"));
    // O aviso fica até o som chegar, e o botão fora do Scriba faz o mesmo.
    recording.rig.shows(MUTE);
    let shown = delivered(&recording).remove(0);
    let action_id = Some(shown.actions[0].id.clone());
    let response = SystemNotificationResponse {
        tag: shown.tag,
        action_id,
    };
    recording
        .rig
        .cx
        .cx
        .simulate_system_notification_response(response);
    settle(recording.rig.cx);
    recording.rig.shows(MUTE);
}

#[gpui_kit::test]
fn a_meeting_with_no_sound_at_all_says_both(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    listen(&mut recording, "cmd.audio_record_meeting", 61, false);
    recording.rig.shows(MUTE);
    recording.rig.shows(COMPUTER);
    // Nenhum dos dois diz que o outro está sendo gravado.
    recording.rig.until("os dois avisos", |rig| {
        rig.cx.cx.delivered_system_notifications().len() == 2
    });
    stop(&mut recording, "Reunião ");
    recording.rig.shows("audio-silence");
    assert_eq!(notices(&mut recording.rig), 1);
    assert_eq!(delivered(&recording), []);
}

#[gpui_kit::test]
fn a_meeting_without_the_microphone_says_so_at_the_end(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    listen(&mut recording, "cmd.audio_record_meeting", 5, true);
    stop(&mut recording, "Reunião ");
    recording.rig.shows("audio-only-computer");
    recording.rig.click("show-recording");
}

#[gpui_kit::test]
fn a_recording_without_sound_says_so_too(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    listen(&mut recording, "cmd.audio_record", 61, false);
    recording.rig.shows(MUTE);
    // Só o microfone é gravado: não há computador para citar.
    let body = delivered(&recording)[0].body.clone();
    assert!(!body.contains("computador"), "{body}");
    stop(&mut recording, "Gravação ");
    recording.rig.shows("audio-silence");
}
