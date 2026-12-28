//! O tocador com uma saída de mentira, que "toca" só o que o teste deixa.
//!
//! As amostras de `tests/fixtures` são um tom de 440 Hz de 2 s, feitas com
//! `ffmpeg -f lavfi -i sine=frequency=440:duration=2 -map_metadata -1
//! -fflags +bitexact -flags:a +bitexact` mais, por arquivo:
//! `-ar 8000 -ac 1 -c:a pcm_s16le tone.wav`, `-ar 8000 -ac 1 -c:a flac
//! tone.flac`, `-ar 22050 -ac 2 -c:a libmp3lame -q:a 6 tone.mp3`, `-ar 22050
//! -ac 1 -c:a aac -b:a 48k tone.m4a`, `-ar 22050 -ac 2 -c:a libvorbis -q:a 2
//! tone.ogg` e `-ar 22050 -ac 1 -c:a libmp3lame -q:a 6 -write_xing 0
//! -id3v2_version 0 headerless.mp3`.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::frequency;
use crate::testing::{Deck, FakeOutput, Tape};
use crate::wav::WavWriter;
use crate::{PlayError, Playback, Player, duration, flac};

const FIVE: [&str; 5] = ["tone.wav", "tone.flac", "tone.mp3", "tone.m4a", "tone.ogg"];

struct Rig {
    player: Player,
    deck: Arc<Deck>,
    playback: async_channel::Receiver<Playback>,
}

fn rig() -> Rig {
    let deck = Arc::new(Deck::default());
    let player = Player::new(Arc::new(FakeOutput(deck.clone()))).unwrap();
    let playback = player.playback();
    Rig {
        player,
        deck,
        playback,
    }
}

impl Rig {
    /// O próximo aviso que satisfaz `wanted`.
    fn until(&self, wanted: impl Fn(&Playback) -> bool) -> Playback {
        let started = Instant::now();
        let mut last = None;
        while started.elapsed() < Duration::from_secs(20) {
            match self.playback.try_recv() {
                Ok(now) if wanted(&now) => return now,
                Ok(now) => last = Some(now),
                Err(async_channel::TryRecvError::Empty) => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(error) => panic!("the player is gone ({error}): {last:?}"),
            }
        }
        panic!("never came; the last one was {last:?}");
    }

    fn allow(&self, frames: u64) {
        self.deck.allowed.store(frames, Ordering::SeqCst);
    }

    /// Deixa tocar até o fim.
    fn finish(&self) -> Playback {
        self.allow(u64::MAX);
        self.until(|now| !now.playing)
    }

    fn tapes(&self) -> Vec<Tape> {
        self.deck.tapes.lock().unwrap().clone()
    }

    fn last_tape(&self) -> Tape {
        self.tapes().pop().unwrap()
    }
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn close(got: f64, want: f64) -> bool {
    // Os formatos com perda acrescentam um pouco de silêncio nas pontas.
    (got - want).abs() < 0.1
}

#[test]
fn every_format_plays_whole() {
    for name in FIVE {
        let rig = rig();
        let length = duration(&fixture(name)).unwrap();
        assert!(close(length.as_secs_f64(), 2.), "{name}: {length:?}");
        rig.player.play(fixture(name));
        let end = rig.finish();
        assert_eq!(end.error, None, "{name}");
        assert_eq!(end.duration, Some(length), "{name}");
        assert_eq!(end.position, length, "{name}");
        let tape = rig.last_tape();
        assert!(!tape.open, "{name}");
        assert!(close(tape.seconds(), 2.), "{name}: {}", tape.seconds());
    }
}

#[test]
fn the_position_is_what_came_out_not_what_was_read() {
    let rig = rig();
    rig.player.play(fixture("tone.wav"));
    let start = rig.until(|now| now.playing);
    assert_eq!(start.position, Duration::ZERO);
    assert!(rig.last_tape().seconds() >= 0.2);
    rig.allow(4_000);
    rig.until(|now| now.position == millis(500));
}

#[test]
fn a_pause_holds_the_position_and_resume_continues_from_it() {
    let rig = rig();
    rig.player.play(fixture("tone.wav"));
    rig.allow(4_000);
    rig.until(|now| now.position == millis(500));
    rig.player.pause();
    let paused = rig.until(|now| !now.playing);
    assert_eq!(paused.position, millis(500));
    assert!(!rig.last_tape().open);

    rig.allow(0);
    rig.player.resume();
    assert_eq!(rig.until(|now| now.playing).position, millis(500));
    let end = rig.finish();
    assert_eq!(end.position, millis(2_000));
    assert_eq!(rig.last_tape().seconds(), 1.5);

    // Do fim, continuar é tocar de novo.
    rig.allow(0);
    rig.player.resume();
    assert_eq!(rig.until(|now| now.playing).position, Duration::ZERO);
}

#[test]
fn seeking_lands_where_asked_in_every_format() {
    for name in FIVE {
        let rig = rig();
        rig.player.play(fixture(name));
        rig.player.seek(millis(1_200));
        rig.until(|now| now.position == millis(1_200));
        let end = rig.finish();
        assert_eq!(end.error, None, "{name}");
        let left = end.duration.unwrap().as_secs_f64() - 1.2;
        let played = rig.last_tape().seconds();
        assert!(close(played, left), "{name}: {played} of {left}");
    }
}

#[test]
fn seeking_while_paused_or_past_the_end() {
    let rig = rig();
    rig.player.play(fixture("tone.wav"));
    rig.player.pause();
    rig.until(|now| !now.playing);
    rig.player.seek(millis(1_500));
    let moved = rig.until(|now| now.position == millis(1_500));
    assert!(!moved.playing);
    assert_eq!(rig.tapes().len(), 1);

    rig.player.seek(millis(9_000));
    rig.until(|now| now.position == millis(2_000));
    rig.player.seek(millis(500));
    rig.player.resume();
    rig.until(|now| now.playing && now.position == millis(500));
    rig.player.seek(millis(9_000));
    let end = rig.until(|now| !now.playing);
    assert_eq!((end.position, end.error), (millis(2_000), None));
}

#[test]
fn faster_is_shorter_at_the_same_pitch() {
    let rig = rig();
    rig.player.set_speed(1.5);
    rig.player.play(fixture("tone.wav"));
    let end = rig.finish();
    assert_eq!(end.position, millis(2_000));
    let tape = rig.last_tape();
    assert!(
        (tape.seconds() - 2. / 1.5).abs() < 0.001,
        "{}",
        tape.seconds()
    );
    let heard = frequency(&tape.sound, tape.rate);
    assert!((heard - 440.).abs() < 3., "{heard}");
    // Sem buracos nem batimento: o volume não muda de um pedaço a outro.
    let (blocks, _) = tape.sound.as_chunks::<80>();
    let loudness: Vec<f32> = blocks
        .iter()
        .map(|block| (block.iter().map(|s| s * s).sum::<f32>() / 80.).sqrt())
        .collect();
    let level = loudness.iter().sum::<f32>() / loudness.len() as f32;
    for (at, block) in loudness.iter().enumerate().take(loudness.len() - 2) {
        assert!((block - level).abs() < level * 0.1, "{at}: {block} {level}");
    }
}

#[test]
fn a_new_speed_takes_over_where_the_old_one_was() {
    let rig = rig();
    rig.player.play(fixture("tone.wav"));
    rig.allow(4_000);
    rig.until(|now| now.position == millis(500));
    // Fora da faixa fica no limite; o que não é número é ignorado.
    rig.player.set_speed(8.);
    rig.player.set_speed(f32::NAN);
    // Meio segundo da saída nova, a 2×, é um segundo do arquivo.
    rig.until(|now| now.position == millis(1_500));
    assert_eq!(rig.tapes().len(), 2);
}

#[test]
fn another_audio_stops_the_previous_one() {
    let rig = rig();
    rig.player.play(fixture("tone.wav"));
    rig.allow(4_000);
    rig.until(|now| now.position == millis(500));
    rig.allow(0);
    rig.player.play(fixture("tone.flac"));
    let now = rig.until(|now| now.path == fixture("tone.flac"));
    assert!(now.playing);
    assert_eq!(now.position, Duration::ZERO);
    let open: Vec<bool> = rig.tapes().iter().map(|tape| tape.open).collect();
    assert_eq!(open, [false, true]);
}

#[test]
fn seeks_in_a_row_open_only_the_last_one() {
    let rig = rig();
    rig.player.play(fixture("tone.wav"));
    rig.until(|now| now.playing);
    // Com as fitas presas a thread não anda, e os pulos se acumulam.
    let held = rig.deck.tapes.lock().unwrap();
    for step in 1..=20 {
        rig.player.seek(millis(step * 50));
    }
    drop(held);
    rig.until(|now| now.position == millis(1_000));
    // O primeiro pulo pode ter sido atendido antes de os outros chegarem.
    let opened = rig.tapes().len();
    assert!(opened <= 3, "{opened}");
    // A velocidade que já está não abre de novo.
    rig.player.set_speed(1.);
    rig.player.pause();
    rig.until(|now| !now.playing);
    assert_eq!(rig.tapes().len(), opened);
}

#[test]
fn seeking_past_the_end_before_it_is_known_is_the_end() {
    let rig = rig();
    rig.player.play(fixture("headerless.mp3"));
    rig.player.seek(millis(9_000));
    let end = rig.until(|now| !now.playing && now.duration.is_some());
    assert_eq!(end.error, None);
    assert_eq!(Some(end.position), end.duration);
}

#[test]
fn an_mp3_without_a_header_is_counted_in_the_background() {
    let rig = rig();
    rig.player.play(fixture("headerless.mp3"));
    assert_eq!(rig.until(|_| true).duration, None);
    let length = rig.until(|now| now.duration.is_some()).duration.unwrap();
    assert!(close(length.as_secs_f64(), 2.), "{length:?}");
    assert_eq!(duration(&fixture("headerless.mp3")), Ok(length));
    let end = rig.finish();
    assert_eq!(end.position, length);
}

#[test]
fn a_bad_file_is_an_error_and_the_player_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let rig = rig();
    let fails = |path: PathBuf, error: PlayError| {
        rig.player.play(path.clone());
        let now = rig.until(|now| now.path == path);
        assert_eq!((now.playing, now.error), (false, Some(error)), "{path:?}");
    };
    let missing = dir.path().join("gone.flac");
    fails(missing, PlayError::File(io::ErrorKind::NotFound));
    for name in ["notes.wma", "broken.flac", "broken.m4a"] {
        let path = dir.path().join(name);
        fs::write(&path, "not a sound ".repeat(100)).unwrap();
        fails(path, PlayError::Format);
    }
    rig.player.play(fixture("tone.wav"));
    assert_eq!(rig.finish().error, None);
}

#[test]
fn a_file_cut_anywhere_does_not_stop_the_player() {
    let dir = tempfile::tempdir().unwrap();
    let rig = rig();
    for name in FIVE.into_iter().chain(["headerless.mp3"]) {
        let whole = fs::read(fixture(name)).unwrap();
        // Todo o começo, onde ficam os cabeçalhos, e depois aos saltos.
        let cuts = (0..100).chain((100..whole.len()).step_by(whole.len() / 20));
        for cut in cuts {
            let path = dir.path().join(format!("{cut}-{name}"));
            fs::write(&path, &whole[..cut.min(whole.len())]).unwrap();
            rig.player.play(path.clone());
            rig.until(|now| now.path == path);
        }
        // E um cortado no meio, tocado até onde vai.
        let path = dir.path().join(name);
        fs::write(&path, &whole[..whole.len() / 2]).unwrap();
        rig.player.play(path.clone());
        if rig.until(|now| now.path == path).playing {
            rig.finish();
            rig.allow(0);
        }
    }
    rig.player.play(fixture("tone.wav"));
    rig.until(|now| now.path == fixture("tone.wav"));
    assert_eq!(rig.finish().error, None);
}

#[test]
fn an_output_that_goes_away_stops_with_an_error() {
    let rig = rig();
    rig.player.play(fixture("tone.wav"));
    rig.allow(4_000);
    rig.until(|now| now.position == millis(500));
    rig.deck.broken.store(true, Ordering::SeqCst);
    let now = rig.until(|now| !now.playing);
    assert_eq!(now.error, Some(PlayError::Output("unplugged".into())));
    assert_eq!(now.position, millis(500));
}

/// Uma reunião de `seconds`, com um valor fixo em cada canal, e o mesmo som sem
/// a marca.
fn meeting(dir: &std::path::Path, seconds: usize, sides: [i16; 2]) -> [PathBuf; 2] {
    let (wav, marked, plain) = (
        dir.join("a.wav"),
        dir.join("Renomeada.flac"),
        dir.join("Estéreo.flac"),
    );
    let mut out = WavWriter::new(fs::File::create(&wav).unwrap(), 16_000, 2).unwrap();
    out.write(&sides.repeat(16_000 * seconds)).unwrap();
    out.update_header().unwrap();
    flac::encode(&wav, &marked).unwrap();
    // O bloco do formato passa a ser o último, e o da marca sai.
    let mut bytes = fs::read(&marked).unwrap();
    let after = 4 + 4 + 34;
    let mark = usize::from(bytes[after + 3]);
    bytes.drain(after..after + 4 + mark);
    bytes[4] |= 0x80;
    fs::write(&plain, bytes).unwrap();
    [marked, plain]
}

#[test]
fn a_meeting_plays_both_sides_in_one_channel() {
    let dir = tempfile::tempdir().unwrap();
    let (own, computer) = (8_192, 4_096);
    let [marked, plain] = meeting(dir.path(), 2, [own, computer]);
    let rig = rig();
    rig.player.play(marked);
    let end = rig.finish();
    assert_eq!((end.error, end.position), (None, millis(2_000)));
    let tape = rig.last_tape();
    assert_eq!((tape.channels, tape.seconds()), (1, 2.));
    assert!(
        tape.sound
            .iter()
            .all(|sample| (sample - 0.375).abs() < 1e-3)
    );

    // Um estéreo qualquer continua com cada canal num ouvido.
    rig.player.play(plain);
    rig.until(|now| now.playing);
    assert_eq!(rig.finish().error, None);
    let tape = rig.last_tape();
    assert_eq!((tape.channels, tape.seconds()), (2, 2.));
    assert!((tape.sound[0] - 0.25).abs() < 1e-3 && (tape.sound[1] - 0.125).abs() < 1e-3);
}

#[test]
fn a_meeting_is_heard_from_the_middle_and_does_not_overflow() {
    let dir = tempfile::tempdir().unwrap();
    let [marked, _] = meeting(dir.path(), 2, [30_000, 30_000]);
    let rig = rig();
    rig.player.play_from(marked, millis(1_500));
    let end = rig.finish();
    assert_eq!((end.error, end.position), (None, millis(2_000)));
    let tape = rig.last_tape();
    assert!(close(tape.seconds(), 0.5), "{}", tape.seconds());
    assert!(tape.sound.iter().all(|sample| *sample == 1.));
}
