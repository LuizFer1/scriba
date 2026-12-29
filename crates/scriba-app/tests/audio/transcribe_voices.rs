//! Uma reunião com as vozes separadas: a fila espera os dois modelos, e segue
//! sem o de vozes se a pessoa preferir.

use std::sync::atomic::Ordering;
use std::time::Duration;

use gpui_kit::TestAppContext;
use scriba_plugin_audio::transcribe::{DownloadError, Event, Stage, State};
use scriba_shell::testing::*;

use super::transcribe::{Desk, desk};

impl Desk<'_> {
    /// Deixa pronto o modelo de vozes.
    fn has_voices(&mut self) {
        let voices = self.voices();
        self.download(voices);
        self.becomes(voices, State::Ready);
    }
}

#[gpui_kit::test]
fn the_voices_go_to_the_process_only_when_asked(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.has_voices();
    desk.ask("a.wav");
    let plain = desk.started(1);
    assert_eq!(plain.job.voices, None);
    plain.say(Event::Done);

    desk.ask_for("c.wav", true);
    let split = desk.started(2);
    let voices = desk.voices();
    let library = desk.library.clone();
    let file = desk.rig.cx.update(|_, cx| library.read(cx).file(voices));
    assert!(file.is_some());
    assert_eq!(split.job.voices, file);

    // Cada estágio tem a sua porcentagem.
    let total = Duration::from_secs(20);
    split.say(Event::Separating(Duration::from_secs(8), total));
    settle(desk.rig.cx);
    let ticket = desk.ticket("c.wav").unwrap();
    assert_eq!((ticket.0, ticket.2), (Stage::Separating, 40));
    split.say(Event::Loaded(total));
    settle(desk.rig.cx);
    let ticket = desk.ticket("c.wav").unwrap();
    assert_eq!((ticket.0, ticket.2), (Stage::Hearing, 0));
}

#[gpui_kit::test]
fn a_meeting_waits_for_the_voices_and_lets_the_others_pass(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.shelf.allowed.store(1_000_000, Ordering::SeqCst);
    desk.ask_for("a.wav", true);
    desk.ask("c.wav");
    let other = desk.started(1);
    assert_eq!(other.job.audio, desk.audio("c.wav"));
    assert_eq!(desk.ticket("a.wav").unwrap().0, Stage::Waiting);
    other.say(Event::Done);

    desk.shelf.allowed.store(usize::MAX, Ordering::SeqCst);
    assert!(desk.started(2).job.voices.is_some());
}

#[gpui_kit::test]
fn a_meeting_goes_on_without_the_voices(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.shelf.allowed.store(1_000_000, Ordering::SeqCst);
    desk.shelf.broken.store(true, Ordering::SeqCst);
    desk.ask_for("a.wav", true);
    let voices = desk.voices();
    desk.becomes(voices, State::Failed(DownloadError::Interrupted));
    assert_eq!(desk.ticket("a.wav").unwrap().0, Stage::Waiting);
    desk.change(|queue, audio, cx| queue.go_without_voices(audio, cx));
    assert_eq!(desk.started(1).job.voices, None);
}

#[gpui_kit::test]
fn cancelling_stops_the_download_of_the_voices(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.shelf.allowed.store(1_000_000, Ordering::SeqCst);
    desk.ask_for("a.wav", true);
    desk.ask_for("c.wav", true);
    let voices = desk.voices();
    let halfway = State::Downloading {
        received: 1_000_000,
    };
    desk.becomes(voices, halfway);
    // Outra reunião ainda o espera.
    desk.change(|queue, audio, cx| queue.cancel(audio, cx));
    assert_eq!(desk.state(voices), halfway);
    let (queue, audio) = (desk.queue.clone(), desk.audio("c.wav"));
    desk.rig
        .cx
        .update(|_, cx| queue.update(cx, |queue, cx| queue.cancel(&audio, cx)));
    desk.shelf.allowed.store(1_500_000, Ordering::SeqCst);
    desk.rig.until("parar", |rig| {
        let library = desk.library.clone();
        let state = rig.cx.update(|_, cx| library.read(cx).state(voices));
        matches!(state, State::Missing { .. })
    });
}
