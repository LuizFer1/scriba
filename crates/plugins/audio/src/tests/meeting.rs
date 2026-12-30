//! Uma reunião: o microfone num canal e o som do computador no outro.

use std::io::{Seek, Write};
use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::recorder::{Backlog, Once};
use super::{Memory, decode_all, default_of, finish, near, strength};
use crate::testing::{
    COMPUTER_TONE, Feed, Playing, RATE, broken_input, computer, microphone, sound, tone,
};
use crate::{InputError, Missing, RecordError, Recorder, Status, flac};

const OWN_TONE: f32 = 440.;
/// Amostras de um canal em 100 ms do arquivo.
const WINDOW: usize = 1_600;

fn start(out: impl Write + Seek + Send + 'static) -> (Recorder, Feed, Playing) {
    let ((microphone, feed), (computer, playing)) = (microphone(), computer());
    let computer = Some(default_of(computer));
    let recorder = Recorder::start(default_of(microphone), computer, out).unwrap();
    (recorder, feed, playing)
}

/// Os avisos sobre o som do computador; `None` diz que ele voltou.
pub fn missing(told: &[Status]) -> Vec<Option<Missing>> {
    let found = told.iter().filter_map(|status| match status {
        Status::Computer(missing) => Some(*missing),
        _ => None,
    });
    found.collect()
}

/// Os avisos que já chegaram, com a gravação em andamento.
pub fn told(recorder: &Recorder) -> Vec<Status> {
    let status = recorder.status();
    std::iter::from_fn(|| status.try_recv().ok()).collect()
}

/// O microfone e o computador, lidos do FLAC do que está em `out`.
pub fn channels(out: &Memory) -> [Vec<f32>; 2] {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.wav");
    std::fs::write(&path, out.contents()).unwrap();
    split(&path)
}

fn split(wav: &Path) -> [Vec<f32>; 2] {
    let dest = wav.with_extension("flac");
    flac::encode(wav, &dest).unwrap();
    assert!(flac::is_meeting(&dest));
    let (samples, channels, rate) = decode_all(&dest);
    assert_eq!((channels, rate), (2, 16_000));
    [0, 1].map(|channel| samples.iter().skip(channel).step_by(2).copied().collect())
}

/// A altura de um tom em cada 100 ms do canal.
pub fn strengths(channel: &[f32], pitch: f32) -> Vec<f32> {
    let windows = channel.as_chunks::<WINDOW>().0.iter();
    windows
        .map(|window| strength(window, 16_000, pitch))
        .collect()
}

#[test]
fn each_source_has_its_own_channel() {
    let out = Memory::new(usize::MAX);
    let (recorder, feed, playing) = start(out.clone());
    playing.play_with(&feed, 0, 2.0);
    recorder.stop();
    let (told, duration, error) = finish(&recorder);
    assert_eq!(error, None);
    assert_eq!(missing(&told), []);
    assert!(near(duration, 2.0), "{duration:?}");
    let [own, computer] = channels(&out);
    assert_eq!(own.len(), 32_000);
    let inside = 1_600..30_400;
    let of = |channel: &[f32], pitch| strength(&channel[inside.clone()], 16_000, pitch);
    assert!((of(&own, OWN_TONE) - 0.5).abs() < 0.02);
    assert!((of(&computer, COMPUTER_TONE) - 0.5).abs() < 0.02);
    // Nada de um no canal do outro.
    assert!(of(&own, COMPUTER_TONE) < 0.001);
    assert!(of(&computer, OWN_TONE) < 0.001);
}

#[test]
fn a_silent_computer_does_not_shorten_the_meeting() {
    let out = Memory::new(usize::MAX);
    let (recorder, feed, playing) = start(out.clone());
    // O computador só toca entre 1 s e 2 s; antes e depois, não entrega nada.
    let at = feed.play(0, 1.0);
    let at = playing.play_with(&feed, at, 1.0);
    feed.play(at, 1.0);
    recorder.stop();
    let (told, duration, error) = finish(&recorder);
    assert_eq!(error, None);
    assert_eq!(missing(&told), []);
    assert!(near(duration, 3.0), "{duration:?}");
    let [own, computer] = channels(&out);
    assert_eq!((own.len(), computer.len()), (48_000, 48_000));
    let heard = strengths(&computer, COMPUTER_TONE);
    assert!(heard[..10].iter().all(|s| *s < 0.01), "{heard:?}");
    assert!(heard[11..20].iter().all(|s| *s > 0.45), "{heard:?}");
    assert!(heard[21..].iter().all(|s| *s < 0.01), "{heard:?}");
    let spoken = strengths(&own, OWN_TONE);
    assert!(spoken[1..29].iter().all(|s| *s > 0.45), "{spoken:?}");
}

#[test]
fn a_faster_computer_clock_does_not_fall_behind() {
    const LATER: f32 = 2_000.;
    let out = Memory::new(usize::MAX);
    let (recorder, feed, playing) = start(out.clone());
    // A cada 10 ms do microfone vêm 10,5 do computador: em 6 s sobram 300 ms.
    let (own, extra) = (RATE as usize / 100, RATE as usize / 100 * 21 / 20);
    let both = |at: usize, pitch| {
        playing.push(sound(pitch, at * extra, extra));
        feed.push(tone(at * own, own));
    };
    (0..600).for_each(|at| both(at, COMPUTER_TONE));
    (600..700).for_each(|at| both(at, LATER));
    recorder.stop();
    let (_, duration, error) = finish(&recorder);
    assert_eq!(error, None);
    assert!(near(duration, 7.0), "{duration:?}");
    let [_, computer] = channels(&out);
    assert_eq!(computer.len(), 112_000);
    // O tom muda aos 6 s, com 200 ms de atraso no máximo.
    let later = strengths(&computer, LATER);
    assert!(later[..60].iter().all(|s| *s < 0.05), "{later:?}");
    assert!(later[63..69].iter().all(|s| *s > 0.3), "{later:?}");
}

#[test]
fn a_low_rate_microphone_is_raised_to_the_rate_of_the_meeting() {
    let (go, gate) = channel();
    let backlog = Backlog {
        rate: 8_000,
        blocks: vec![vec![0.5; 80]; 100].into(),
        go: gate,
    };
    let own = default_of(Arc::new(Once(Mutex::new(Some(backlog)))));
    let (computer, playing) = computer();
    playing.push(sound(COMPUTER_TONE, 0, RATE as usize));
    let out = Memory::new(usize::MAX);
    let recorder = Recorder::start(own, Some(default_of(computer)), out.clone()).unwrap();
    recorder.stop();
    drop(go);
    let (_, duration, error) = finish(&recorder);
    assert_eq!(error, None);
    assert!(near(duration, 1.0), "{duration:?}");
    let [own, computer] = channels(&out);
    assert_eq!((own.len(), computer.len()), (16_000, 16_000));
    assert!(own[160..15_840].iter().all(|s| (s - 0.5).abs() < 0.01));
    assert!(strength(&computer[1_600..14_400], 16_000, COMPUTER_TONE) > 0.45);
}

#[test]
fn a_pause_leaves_both_out() {
    let out = Memory::new(usize::MAX);
    let (recorder, feed, playing) = start(out.clone());
    const PAUSED: f32 = 2_000.;
    let block = RATE as usize / 100;
    let at = playing.play_with(&feed, 0, 0.5);
    recorder.pause();
    for block_at in (at..at + RATE as usize).step_by(block) {
        playing.push(sound(PAUSED, block_at, block));
        feed.push(sound(PAUSED, block_at, block));
    }
    recorder.resume();
    playing.play_with(&feed, at + RATE as usize, 0.5);
    recorder.stop();
    let (_, duration, error) = finish(&recorder);
    assert_eq!(error, None);
    assert!(near(duration, 1.0), "{duration:?}");
    let [own, computer] = channels(&out);
    let heard = strengths(&computer, COMPUTER_TONE);
    assert_eq!(heard.len(), 10);
    assert!(heard[1..].iter().all(|s| *s > 0.2), "{heard:?}");
    // Do que tocou na pausa, sobram no máximo os 50 ms de atraso do computador.
    for side in [&own, &computer] {
        let paused = strengths(side, PAUSED);
        let but_one = [&paused[..5], &paused[6..]].concat();
        assert!(but_one.iter().all(|s| *s < 0.05), "{paused:?}");
        assert!(paused[5] < 0.3, "{paused:?}");
    }
}

#[test]
fn a_source_that_does_not_open_starts_nothing_and_is_named() {
    let ((own, _feed), (computer, _playing)) = (microphone(), computer());
    let broken = || default_of(broken_input(InputError::Unplugged));
    let cases = [
        (
            broken(),
            default_of(computer),
            RecordError::Input(InputError::Unplugged),
        ),
        (
            default_of(own),
            broken(),
            RecordError::Computer(InputError::Unplugged),
        ),
    ];
    for (own, computer, expected) in cases {
        let out = Memory::new(usize::MAX);
        let recorder = Recorder::start(own, Some(computer), out.clone()).unwrap();
        let (told, duration, error) = finish(&recorder);
        assert_eq!(error, Some(expected));
        assert_eq!((told, duration), (vec![], Duration::ZERO));
        assert!(out.contents().is_empty());
    }
}

#[test]
fn an_output_that_goes_away_leaves_the_microphone_recording() {
    let out = Memory::new(usize::MAX);
    let (recorder, feed, playing) = start(out.clone());
    let at = playing.play_with(&feed, 0, 1.0);
    playing.unplug();
    feed.play(at, 1.0);
    // O aviso chega na hora.
    assert_eq!(missing(&told(&recorder)), [Some(Missing::Lost)]);
    recorder.stop();
    let (told, duration, error) = finish(&recorder);
    assert_eq!(error, None);
    assert_eq!(missing(&told), []);
    assert!(near(duration, 2.0), "{duration:?}");
    let [own, computer] = channels(&out);
    let spoken = strengths(&own, OWN_TONE);
    assert!(spoken[1..19].iter().all(|s| *s > 0.45), "{spoken:?}");
    let heard = strengths(&computer, COMPUTER_TONE);
    assert!(heard[1..10].iter().all(|s| *s > 0.45), "{heard:?}");
    assert!(heard[11..].iter().all(|s| *s < 0.01), "{heard:?}");
}

#[test]
fn a_lost_microphone_ends_the_meeting_and_keeps_it() {
    let out = Memory::new(usize::MAX);
    let (recorder, feed, playing) = start(out.clone());
    playing.play_with(&feed, 0, 1.0);
    feed.fail(InputError::Lost);
    let (_, duration, error) = finish(&recorder);
    assert_eq!(error, Some(RecordError::Input(InputError::Lost)));
    assert!(near(duration, 1.0), "{duration:?}");
    let [own, computer] = channels(&out);
    assert_eq!((own.len(), computer.len()), (16_000, 16_000));
}

#[test]
fn an_output_that_goes_away_before_playing_is_told_at_the_end_too() {
    let (recorder, feed, playing) = start(Memory::new(usize::MAX));
    feed.play(0, 0.5);
    playing.unplug();
    feed.play(0, 0.5);
    recorder.stop();
    let (told, ..) = finish(&recorder);
    let expected = [Some(Missing::Lost), Some(Missing::Silent)];
    assert_eq!(missing(&told), expected);
}

#[test]
fn a_computer_that_never_plays_is_told_at_the_end() {
    for played in [None, Some(0.0005)] {
        let out = Memory::new(usize::MAX);
        let (recorder, feed, playing) = start(out.clone());
        if let Some(noise) = played {
            // Chiado digital não é som.
            playing.push(vec![noise; RATE as usize]);
        }
        feed.play(0, 0.5);
        recorder.stop();
        let (told, duration, error) = finish(&recorder);
        assert_eq!(error, None);
        assert_eq!(missing(&told), [Some(Missing::Silent)]);
        assert!(near(duration, 0.5), "{duration:?}");
        assert_eq!(channels(&out)[0].len(), 8_000);
    }
}
