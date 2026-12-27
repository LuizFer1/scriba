//! O FLAC e as gravações que sobraram.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{decode, finish, near, start};
use crate::pending::{self, Target};
use crate::wav::WavWriter;
use crate::{flac, pending::Pending};

fn wav(path: &Path, rate: u32, samples: &[i16]) {
    let mut wav = WavWriter::new(fs::File::create(path).unwrap(), rate).unwrap();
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
        wav(&source, 8_000, &ramp(len));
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
    wav(&source, 16_000, &[]);
    assert!(flac::encode(&source, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn a_wav_cut_anywhere_is_still_a_recording() {
    let dir = tempfile::tempdir().unwrap();
    let (source, dest) = (dir.path().join("a.wav"), dir.path().join("a.flac"));
    wav(&source, 16_000, &ramp(400));
    let whole = fs::read(&source).unwrap();
    for cut in 0..=whole.len() {
        fs::write(&source, &whole[..cut]).unwrap();
        let samples = cut.saturating_sub(44) / 2;
        let encoded = flac::encode(&source, &dest);
        assert_eq!(encoded.is_ok(), samples > 0, "cut at {cut}: {encoded:?}");
        if samples > 0 {
            assert_eq!(decode(&dest).0.len(), samples.max(32), "cut at {cut}");
        }
    }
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

    fs::write(path.with_extension("json"), "{ quebrado").unwrap();
    let found = pending::list(&recordings);
    assert_eq!(notes(&found), [None]);
    assert!(near(found[0].duration, 1.0));
}
