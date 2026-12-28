//! O FLAC e as gravações que sobraram.

use std::fs;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{Memory, decode, decode_all, default_of, finish, near, start};
use crate::pending::{self, Target};
use crate::wav::WavWriter;
use crate::{Recorder, flac, pending::Pending, testing};

fn wav(path: &Path, rate: u32, channels: u16, samples: &[i16]) {
    let mut wav = WavWriter::new(fs::File::create(path).unwrap(), rate, channels).unwrap();
    wav.write(samples).unwrap();
    wav.update_header().unwrap();
}

fn ramp(len: usize) -> Vec<i16> {
    (0..len).map(|n| (n % 2000) as i16 * 16).collect()
}

#[test]
fn flac_keeps_every_sample_of_any_length() {
    let dir = tempfile::tempdir().unwrap();
    let (source, dest) = (dir.path().join("a.wav"), dir.path().join("a.flac"));
    for len in [5, 1600, 4096, 4096 + 5, 20_000] {
        wav(&source, 8_000, 1, &ramp(len));
        flac::encode(&source, &dest).unwrap();
        let (samples, rate) = decode(&dest);
        assert_eq!(rate, 8_000);
        // Um último quadro curto demais é completado com silêncio.
        let short = len % 4096;
        let padded = if (1..32).contains(&short) {
            len + 32 - short
        } else {
            len
        };
        assert_eq!(samples.len(), padded, "{len}");
        for (got, want) in samples.iter().zip(ramp(len)) {
            assert!((got * 32768. - f32::from(want)).abs() < 1., "{len}");
        }
    }
    let left: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(left.len(), 2, "{left:?}");
}

#[test]
fn nothing_recorded_makes_no_flac() {
    let dir = tempfile::tempdir().unwrap();
    let (source, dest) = (dir.path().join("a.wav"), dir.path().join("a.flac"));
    wav(&source, 16_000, 1, &[]);
    assert!(flac::encode(&source, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn a_wav_cut_anywhere_is_still_a_recording() {
    let dir = tempfile::tempdir().unwrap();
    let (source, dest) = (dir.path().join("a.wav"), dir.path().join("a.flac"));
    for channels in [1, 2] {
        wav(&source, 16_000, channels, &ramp(400));
        let whole = fs::read(&source).unwrap();
        for cut in 0..=whole.len() {
            fs::write(&source, &whole[..cut]).unwrap();
            let frames = cut.saturating_sub(44) / 2 / usize::from(channels);
            let encoded = flac::encode(&source, &dest);
            assert_eq!(encoded.is_ok(), frames > 0, "cut at {cut}: {encoded:?}");
            if frames > 0 {
                let (samples, found, _) = decode_all(&dest);
                assert_eq!(found, channels);
                let kept = samples.len() / usize::from(channels);
                assert_eq!(kept, frames.max(32), "cut at {cut}");
            }
        }
    }
}

#[test]
fn a_meeting_keeps_each_channel_and_its_mark() {
    let dir = tempfile::tempdir().unwrap();
    let (source, dest) = (dir.path().join("a.wav"), dir.path().join("a.flac"));
    for frames in [5, 4096, 4096 + 5, 20_000] {
        let (own, computer) = (ramp(frames), vec![-300; frames]);
        let both: Vec<i16> = own
            .iter()
            .zip(&computer)
            .flat_map(|(a, b)| [*a, *b])
            .collect();
        wav(&source, 16_000, 2, &both);
        flac::encode(&source, &dest).unwrap();
        let (samples, channels, rate) = decode_all(&dest);
        assert_eq!((channels, rate), (2, 16_000));
        let short = frames % 4096;
        let padded = if short < 32 && short > 0 {
            frames + 32 - short
        } else {
            frames
        };
        assert_eq!(samples.len(), padded * 2, "{frames}");
        for (got, want) in samples.iter().zip(&both) {
            assert!((got * 32768. - f32::from(*want)).abs() < 1., "{frames}");
        }
        assert!(flac::is_meeting(&dest));
    }
}

#[test]
fn the_mark_survives_another_program() {
    let dir = tempfile::tempdir().unwrap();
    let (source, dest) = (dir.path().join("a.wav"), dir.path().join("a.flac"));
    wav(&source, 16_000, 2, &ramp(8_192));
    flac::encode(&source, &dest).unwrap();
    let whole = fs::read(&dest).unwrap();

    // Outro editor de etiquetas: um bloco vazio antes, mais um comentário e o
    // nome em minúsculas.
    let info = &whole[4..4 + 4 + 34];
    let mut comments = b"\x05\0\0\0Other\x02\0\0\0\x07\0\0\0TITLE=x".to_vec();
    comments.extend(b"\x18\0\0\0scriba_recording=meeting");
    let mut edited = [b"fLaC", info, b"\x01\0\0\x03\0\0\0"].concat();
    edited.extend([0x84, 0, 0, comments.len() as u8]);
    edited.extend(&comments);
    let renamed = dir.path().join("Conversa.flac");
    fs::write(&renamed, &edited).unwrap();
    assert!(flac::is_meeting(&renamed));

    // Cortado no meio do cabeçalho, ou sem a marca.
    fs::write(&renamed, &edited[..60]).unwrap();
    assert!(!flac::is_meeting(&renamed));
    wav(&source, 16_000, 1, &ramp(8_192));
    flac::encode(&source, &dest).unwrap();
    assert!(!flac::is_meeting(&dest));
    assert!(!flac::is_meeting(&source));
    assert!(!flac::is_meeting(&dir.path().join("missing.flac")));
}

fn target() -> Target {
    Target {
        vault: "C:/notas".into(),
        note: "Reunião.md".into(),
        position: 12,
    }
}

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn notes(found: &[Pending]) -> Vec<Option<&Target>> {
    found
        .iter()
        .map(|pending| pending.target.as_ref())
        .collect()
}

#[test]
fn lists_what_was_left_behind() {
    let dir = tempfile::tempdir().unwrap();
    let recordings = dir.path().join("recordings");
    assert!(pending::list(&recordings).is_empty());

    let (path, out) = pending::create(&recordings, target(), at(100)).unwrap();
    let (recorder, feed) = start(out);
    feed.play(0, 1.0);
    recorder.stop();
    finish(&recorder);
    // Outra no mesmo instante, que nunca ouviu nada.
    let (empty, _) = pending::create(&recordings, target(), at(100)).unwrap();
    assert_ne!(empty, path);

    let found = pending::list(&recordings);
    assert_eq!(notes(&found), [Some(&target())]);
    assert_eq!(found[0].wav, path);
    assert_eq!(found[0].started, at(100));
    assert!(near(found[0].duration, 1.0), "{:?}", found[0].duration);
    assert!(!found[0].meeting);

    fs::write(path.with_extension("json"), "{ quebrado").unwrap();
    let found = pending::list(&recordings);
    assert_eq!(notes(&found), [None]);
    assert!(near(found[0].duration, 1.0));
}

#[test]
fn a_meeting_left_behind_is_still_a_meeting() {
    let dir = tempfile::tempdir().unwrap();
    let (path, out) = pending::create(dir.path(), target(), at(100)).unwrap();
    let ((microphone, feed), (computer, playing)) = (testing::microphone(), testing::computer());
    let computer = Some(default_of(computer));
    let recorder = Recorder::start(default_of(microphone), computer, out).unwrap();
    playing.play_with(&feed, 0, 1.2);
    // Como numa queda: o que há no disco até aqui, sem o fim da gravação.
    let left = dir.path().join("crash");
    fs::create_dir(&left).unwrap();
    let wav = left.join(path.file_name().unwrap());
    fs::copy(&path, &wav).unwrap();

    let found = pending::list(&left);
    assert_eq!(found.len(), 1);
    assert!(found[0].meeting);
    let seconds = found[0].duration.as_secs_f64();
    assert!((1.1..=1.2).contains(&seconds), "{seconds}");
    let dest = wav.with_extension("flac");
    flac::encode(&wav, &dest).unwrap();
    assert!(flac::is_meeting(&dest));
    drop(recorder);
}

/// Recusa escrever enquanto `broken` estiver ligado.
struct Failing {
    file: Memory,
    broken: Arc<AtomicBool>,
}

impl Write for Failing {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.file.write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Failing {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

#[test]
fn a_failed_header_does_not_move_the_end() {
    let file = Memory::new(usize::MAX);
    let broken = Arc::new(AtomicBool::new(false));
    let out = Failing {
        file: file.clone(),
        broken: broken.clone(),
    };
    let mut wav = WavWriter::new(out, 16_000, 1).unwrap();
    wav.write(&[1, 2]).unwrap();
    broken.store(true, Ordering::Relaxed);
    assert!(wav.update_header().is_err());
    broken.store(false, Ordering::Relaxed);
    wav.write(&[3]).unwrap();
    assert_eq!(file.contents()[44..], [1, 0, 2, 0, 3, 0]);
}

#[test]
fn a_recording_that_cannot_be_described_leaves_no_file() {
    let dir = tempfile::tempdir().unwrap();
    // Uma pasta no lugar do `.json`.
    let meta = dir.path().join("rec-100000-0.json");
    fs::create_dir(&meta).unwrap();
    assert!(pending::create(dir.path(), target(), at(100)).is_err());
    assert!(!meta.with_extension("wav").exists());
}

#[test]
fn removing_a_recording_takes_every_copy_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let (path, out) = pending::create(dir.path(), target(), at(100)).unwrap();
    drop(out);
    // O que fica se o app cair enquanto compacta.
    fs::write(path.with_extension("flac"), "som").unwrap();
    fs::write(path.with_extension("flac.12.tmp"), "so").unwrap();
    let (other, out) = pending::create(dir.path(), target(), at(100)).unwrap();
    drop(out);
    pending::remove(&path).unwrap();
    let mut left: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    left.sort();
    assert_eq!(left, [other.with_extension("json"), other]);
}
