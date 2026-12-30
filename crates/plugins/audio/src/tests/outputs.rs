//! Uma reunião que toca em outra saída: o aviso de que não chega som do
//! computador e ouvir todas as saídas.

use std::ops::Range;

use super::meeting::{channels, missing, strengths, told};
use super::{Memory, default_of, finish, near};
use crate::testing::{COMPUTER_TONE, Feed, Playing, RATE, computer, microphone_at, sound};
use crate::{ALL_OUTPUTS, InputError, Missing, RecordError, Recorder, Source};

/// O que toca na segunda saída, em Hz.
const OTHER_TONE: f32 = 2_000.;
const QUIET: Option<Missing> = Some(Missing::Quiet);

/// Quadros por segundo do microfone: os do arquivo, para não os converter.
const OWN_RATE: usize = 16_000;

/// Passam `seconds` sem ninguém falar nem nada tocar.
fn quiet(feed: &Feed, seconds: usize) {
    let second = vec![0.; 2 * OWN_RATE];
    (0..seconds).for_each(|_| feed.push(second.clone()));
}

/// Cada saída toca o tom dela por `seconds`, junto com o microfone.
fn play(feed: &Feed, outputs: &[(&Playing, f32)], seconds: usize) {
    let block = RATE as usize / 10;
    for at in 0..seconds * 10 {
        for (output, pitch) in outputs {
            output.push(sound(*pitch, at * block, block));
        }
        feed.push(vec![0.; 2 * OWN_RATE / 10]);
    }
}

type Meeting = (Recorder, Feed, Playing, Memory);

/// Uma reunião que ouve a saída do sistema.
fn start() -> Meeting {
    hearing(None, |_| {})
}

/// Uma reunião que ouve todas as saídas; `prepare` as arruma antes.
fn hearing_all(prepare: impl FnOnce(&Playing)) -> Meeting {
    hearing(Some(ALL_OUTPUTS), prepare)
}

fn hearing(output: Option<&str>, prepare: impl FnOnce(&Playing)) -> Meeting {
    let (microphone, feed) = microphone_at(OWN_RATE as u32);
    let (computer, playing) = computer();
    prepare(&playing);
    let computer = Source {
        input: computer,
        device: output.map(str::to_owned),
    };
    let (own, out) = (default_of(microphone), Memory::new(usize::MAX));
    let recorder = Recorder::start(own, Some(computer), out.clone()).unwrap();
    (recorder, feed, playing, out)
}

/// A altura dos dois tons no som do computador, a cada 100 ms do arquivo.
fn heard(out: &Memory) -> [Vec<f32>; 2] {
    let [_, computer] = channels(out);
    [COMPUTER_TONE, OTHER_TONE].map(|pitch| strengths(&computer, pitch))
}

#[test]
fn a_minute_without_computer_sound_is_told_once() {
    let (recorder, feed, _playing, _) = start();
    quiet(&feed, 40);
    // Pausado, o tempo não conta.
    recorder.pause();
    quiet(&feed, 40);
    recorder.resume();
    quiet(&feed, 19);
    assert_eq!(missing(&told(&recorder)), []);
    quiet(&feed, 2);
    assert_eq!(missing(&told(&recorder)), [QUIET]);
    quiet(&feed, 70);
    assert_eq!(missing(&told(&recorder)), []);
}

#[test]
fn a_brief_sound_is_not_the_meeting() {
    let (recorder, feed, playing, _) = start();
    // Um aviso do Windows, e nada mais.
    play(&feed, &[(&playing, COMPUTER_TONE)], 4);
    quiet(&feed, 59);
    assert_eq!(missing(&told(&recorder)), []);
    quiet(&feed, 2);
    assert_eq!(missing(&told(&recorder)), [QUIET]);
    // Outro aviso não quer dizer que os participantes chegaram.
    play(&feed, &[(&playing, COMPUTER_TONE)], 5);
    assert_eq!(missing(&told(&recorder)), []);
    play(&feed, &[(&playing, COMPUTER_TONE)], 2);
    assert_eq!(missing(&told(&recorder)), [None]);
    // Depois de ouvidos, eles podem ficar calados por um tempo, mas não por
    // cinco minutos: a reunião pode ter passado para outra saída.
    quiet(&feed, 295);
    assert_eq!(missing(&told(&recorder)), []);
    quiet(&feed, 6);
    assert_eq!(missing(&told(&recorder)), [QUIET]);
    play(&feed, &[(&playing, COMPUTER_TONE)], 1);
    assert_eq!(missing(&told(&recorder)), [None]);
}

#[test]
fn hearing_every_output_finds_the_meeting() {
    let (recorder, feed, playing, out) = start();
    let headset = playing.plug("wasapi:headset", "Fone Bluetooth");
    quiet(&feed, 61);
    assert_eq!(missing(&told(&recorder)), [QUIET]);
    recorder.hear_all();
    quiet(&feed, 1);
    let both = [(&playing, COMPUTER_TONE), (&headset, OTHER_TONE)];
    play(&feed, &both, 2);
    recorder.stop();
    let (rest, duration, error) = finish(&recorder);
    assert_eq!((missing(&rest), error), (vec![], None));
    assert!(near(duration, 64.), "{duration:?}");
    // As duas entram no mesmo canal, sem uma abaixar a outra.
    for heard in heard(&out) {
        assert!(heard[..620].iter().all(|s| *s < 0.01), "{heard:?}");
        assert!(heard[621..].iter().all(|s| *s > 0.45), "{heard:?}");
    }
}

#[test]
fn every_output_silent_is_told_again() {
    let (recorder, feed, _playing, _) = start();
    quiet(&feed, 61);
    recorder.hear_all();
    quiet(&feed, 59);
    assert_eq!(missing(&told(&recorder)), [QUIET]);
    quiet(&feed, 2);
    assert_eq!(missing(&told(&recorder)), [QUIET]);
}

#[test]
fn hearing_every_output_replaces_a_lost_one() {
    let (recorder, feed, playing, out) = start();
    let headset = playing.plug("wasapi:headset", "Fone Bluetooth");
    quiet(&feed, 1);
    playing.unplug();
    quiet(&feed, 1);
    assert_eq!(missing(&told(&recorder)), [Some(Missing::Lost)]);
    recorder.hear_all();
    quiet(&feed, 1);
    play(&feed, &[(&headset, OTHER_TONE)], 1);
    recorder.stop();
    let (rest, _, error) = finish(&recorder);
    assert_eq!((missing(&rest), error), (vec![], None));
    let [_, heard] = heard(&out);
    assert!(heard[31..].iter().all(|s| *s > 0.45), "{heard:?}");
}

#[test]
fn with_no_output_left_it_is_lost_until_one_comes() {
    let (recorder, feed, playing, _) = start();
    quiet(&feed, 1);
    playing.unplug();
    quiet(&feed, 1);
    recorder.hear_all();
    quiet(&feed, 1);
    let lost = Some(Missing::Lost);
    assert_eq!(missing(&told(&recorder)), [lost, lost]);
    let headset = playing.plug("wasapi:headset", "Fone Bluetooth");
    quiet(&feed, 6);
    assert_eq!(missing(&told(&recorder)), [None]);
    drop(headset);
}

#[test]
fn an_output_that_appears_joins_and_one_that_goes_leaves() {
    let (recorder, feed, playing, out) = hearing_all(|_| {});
    play(&feed, &[(&playing, COMPUTER_TONE)], 1);
    let headset = playing.plug("wasapi:headset", "Fone Bluetooth");
    // De 1 s a 7 s, há tempo para ela ser encontrada.
    quiet(&feed, 6);
    let both = [(&playing, COMPUTER_TONE), (&headset, OTHER_TONE)];
    play(&feed, &both, 1);
    playing.unplug();
    play(&feed, &[(&headset, OTHER_TONE)], 1);
    recorder.stop();
    let (told, _, error) = finish(&recorder);
    assert_eq!((missing(&told), error), (vec![], None));
    let [first, second] = heard(&out);
    assert!(first[71..80].iter().all(|s| *s > 0.45), "{first:?}");
    assert!(first[81..].iter().all(|s| *s < 0.01), "{first:?}");
    assert!(second[71..].iter().all(|s| *s > 0.45), "{second:?}");
}

#[test]
fn nothing_is_lost_while_another_output_opens() {
    let (recorder, feed, playing, out) = hearing_all(|_| {});
    let (block, half) = (RATE as usize / 10, RATE as usize / 2);
    let play = |blocks: Range<usize>| {
        for at in blocks {
            playing.push(sound(COMPUTER_TONE, at * block, block));
            feed.push(vec![0.; 2 * OWN_RATE / 10]);
        }
    };
    play(0..1);
    let headset = playing.plug("wasapi:headset", "Fone Bluetooth");
    // A procura vem aos 5 s, e o fone leva meio segundo para abrir.
    headset.open_during(&playing, sound(COMPUTER_TONE, 50 * block, half));
    play(1..50);
    feed.push(vec![0.; OWN_RATE]);
    play(55..70);
    recorder.stop();
    let (_, duration, _) = finish(&recorder);
    assert!(near(duration, 7.), "{duration:?}");
    let [heard, _] = heard(&out);
    assert!(heard[1..].iter().all(|s| *s > 0.45), "{heard:?}");
}

#[test]
fn an_output_that_was_busy_is_heard_later() {
    let mut busy = None;
    let (recorder, feed, _playing, out) = hearing_all(|playing| {
        let other = playing.plug("wasapi:busy", "Em uso");
        other.refuse(Some(InputError::Other("em uso".into())));
        busy = Some(other);
    });
    let busy = busy.unwrap();
    quiet(&feed, 1);
    busy.refuse(None);
    quiet(&feed, 5);
    play(&feed, &[(&busy, OTHER_TONE)], 1);
    recorder.stop();
    finish(&recorder);
    let [_, heard] = heard(&out);
    assert!(heard[61..].iter().all(|s| *s > 0.45), "{heard:?}");
}

#[test]
fn an_output_that_does_not_open_leaves_the_others() {
    let denied = || InputError::Other("em uso".into());
    let (recorder, feed, playing, out) = hearing_all(|playing| {
        let busy = playing.plug("wasapi:busy", "Em uso");
        busy.refuse(Some(denied()));
    });
    play(&feed, &[(&playing, COMPUTER_TONE)], 1);
    recorder.stop();
    let (told, _, error) = finish(&recorder);
    assert_eq!((missing(&told), error), (vec![], None));
    let [heard, _] = heard(&out);
    assert!(heard[1..].iter().all(|s| *s > 0.45), "{heard:?}");

    // Nenhuma abre, ou não há nenhuma.
    let (recorder, ..) = hearing_all(|playing| playing.refuse(Some(denied())));
    assert_eq!(finish(&recorder).2, Some(RecordError::Computer(denied())));
    let (recorder, ..) = hearing_all(Playing::unplug);
    let none = RecordError::Computer(InputError::NoDevice);
    assert_eq!(finish(&recorder).2, Some(none));
}
