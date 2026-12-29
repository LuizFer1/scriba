//! Um microfone que não dá som nenhum: mudo no fone ou no sistema.

use super::meeting::told;
use super::{Memory, default_of, finish};
use crate::testing::{Feed, microphone_at};
use crate::{Missing, Recorder, Status};

/// Quadros por segundo: os do arquivo, para não os converter.
const RATE: usize = 16_000;
const QUIET: Option<Missing> = Some(Missing::Quiet);
const SILENT: Option<Missing> = Some(Missing::Silent);

fn start() -> (Recorder, Feed) {
    let (microphone, feed) = microphone_at(RATE as u32);
    let out = Memory::new(usize::MAX);
    let recorder = Recorder::start(default_of(microphone), None, out).unwrap();
    (recorder, feed)
}

/// Passam `seconds` com o microfone em `level`.
fn hears(feed: &Feed, level: f32, seconds: f32) {
    let frames = (seconds * RATE as f32) as usize;
    let sound: Vec<f32> = (0..2 * frames)
        .map(|at| if at / 2 % 2 == 0 { level } else { -level })
        .collect();
    sound
        .chunks(2 * RATE)
        .for_each(|second| feed.push(second.to_vec()));
}

/// O que se disse do microfone.
fn microphone(told: &[Status]) -> Vec<Option<Missing>> {
    let of = |status: &Status| match status {
        Status::Microphone(missing) => Some(*missing),
        _ => None,
    };
    told.iter().filter_map(of).collect()
}

/// Para de gravar.
fn at_the_end(recorder: &Recorder) -> Vec<Option<Missing>> {
    recorder.stop();
    microphone(&finish(recorder).0)
}

#[test]
fn a_mute_microphone_is_told_after_a_minute_and_taken_back() {
    let (recorder, feed) = start();
    // O estalo do fone ao ligar não é voz.
    hears(&feed, 0.2, 0.01);
    hears(&feed, 0., 58.);
    assert_eq!(microphone(&told(&recorder)), []);
    hears(&feed, 0., 3.);
    assert_eq!(microphone(&told(&recorder)), [QUIET]);
    hears(&feed, 0., 70.);
    assert_eq!(microphone(&told(&recorder)), []);
    hears(&feed, 0.05, 1.);
    assert_eq!(microphone(&told(&recorder)), [None]);
    // Um fone que corta o ruído fica em zero enquanto a pessoa só ouve.
    hears(&feed, 0., 90.);
    assert_eq!(microphone(&told(&recorder)), []);
    assert_eq!(at_the_end(&recorder), []);
}

#[test]
fn a_recording_without_the_microphone_is_told_at_the_end() {
    let (recorder, feed) = start();
    hears(&feed, 0., 5.);
    assert_eq!(at_the_end(&recorder), [SILENT]);

    // O ruído de uma sala quieta já mostra que ele funciona.
    let (recorder, feed) = start();
    hears(&feed, 0.0005, 5.);
    assert_eq!(at_the_end(&recorder), []);
}
