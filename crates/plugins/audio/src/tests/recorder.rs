use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Memory, default_of, finish, frequency, near, start};
use crate::{Input, InputError, RecordError, Recorder, Status, Stream, flac};

/// Grava num arquivo de verdade e devolve o WAV e o que o FLAC dele tem.
fn flac_of(wav: &std::path::Path) -> (Vec<f32>, u32) {
    let dest = wav.with_extension("flac");
    flac::encode(wav, &dest).unwrap();
    super::decode(&dest)
}

fn file() -> (tempfile::TempDir, std::path::PathBuf, std::fs::File) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.wav");
    let file = std::fs::File::create(&path).unwrap();
    (dir, path, file)
}

#[test]
fn keeps_the_duration_and_the_tone() {
    let (_dir, path, out) = file();
    let (recorder, feed) = start(out);
    feed.play(0, 2.0);
    recorder.stop();
    let (progress, duration, error) = finish(&recorder);
    assert_eq!(error, None);
    assert!(near(duration, 2.0), "{duration:?}");
    // Quatro avisos por segundo; o fim que o filtro segura não avisa.
    assert_eq!(progress.len(), 7, "{progress:?}");
    assert!(
        matches!(progress[0], Status::Progress { level: 5, duration } if near(duration, 0.25)),
        "{progress:?}"
    );
    let (samples, rate) = flac_of(&path);
    assert_eq!(rate, 16_000);
    assert!(
        (samples.len() as i64 - 32_000).abs() < 160,
        "{}",
        samples.len()
    );
    let heard = frequency(&samples, rate);
    assert!((heard - 440.).abs() < 1., "{heard}");
}

#[test]
fn a_pause_is_left_out() {
    let (recorder, feed) = start(Memory::new(usize::MAX));
    let at = feed.play(0, 0.5);
    recorder.pause();
    let at = feed.play(at, 1.0);
    recorder.resume();
    feed.play(at, 0.5);
    recorder.stop();
    let (_, duration, error) = finish(&recorder);
    assert_eq!(error, None);
    assert!(near(duration, 1.0), "{duration:?}");
}

#[test]
fn dropping_the_recorder_stops_it() {
    let out = Memory::new(usize::MAX);
    let (recorder, feed) = start(out.clone());
    feed.play(0, 0.1);
    let status = recorder.status();
    drop(recorder);
    let last = status.recv_blocking().unwrap();
    assert!(
        matches!(last, Status::Ended { error: None, .. }),
        "{last:?}"
    );
    assert_eq!(out.contents().len(), 44 + 1600 * 2);
}

#[test]
fn a_lost_microphone_keeps_what_came() {
    let (_dir, path, out) = file();
    let (recorder, feed) = start(out);
    feed.play(0, 1.0);
    feed.fail(InputError::Lost);
    let (_, duration, error) = finish(&recorder);
    assert_eq!(error, Some(RecordError::Input(InputError::Lost)));
    assert!(near(duration, 1.0), "{duration:?}");
    assert_eq!(flac_of(&path).0.len(), 16_000);
}

#[test]
fn a_full_disk_stops_and_keeps_what_fit() {
    // Cabe o cabeçalho e um segundo, mais um byte solto.
    let out = Memory::new(44 + 32_000 + 1);
    let (recorder, feed) = start(out.clone());
    // O filtro segura os últimos 3 ms: o segundo inteiro pede um pouco mais.
    feed.play(0, 1.0);
    feed.push(super::tone(48_000, 4_800));
    let (_, duration, error) = finish(&recorder);
    assert_eq!(
        error,
        Some(RecordError::Disk(std::io::ErrorKind::StorageFull))
    );
    assert!(near(duration, 1.0), "{duration:?}");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.wav");
    std::fs::write(&path, out.contents()).unwrap();
    assert_eq!(flac_of(&path).0.len(), 16_000);
}

struct Blocked;

impl Input for Blocked {
    fn open(&self, _: Option<&str>) -> Result<Box<dyn Stream>, InputError> {
        Err(InputError::Denied)
    }
}

#[test]
fn a_microphone_that_does_not_open_says_why() {
    let out = Memory::new(usize::MAX);
    let recorder = Recorder::start(default_of(Arc::new(Blocked)), None, out.clone()).unwrap();
    let (_, duration, error) = finish(&recorder);
    assert_eq!(error, Some(RecordError::Input(InputError::Denied)));
    assert_eq!(duration, Duration::ZERO);
    assert!(out.contents().is_empty());
}

#[test]
fn nothing_is_written_after_the_disk_fails() {
    // Enche com um byte solto e logo volta a ter espaço.
    let out = Memory::recovering(44 + 32_000 + 1);
    let (recorder, feed) = start(out.clone());
    feed.play(0, 1.0);
    feed.push(super::tone(48_000, 4_800));
    let (_, _, error) = finish(&recorder);
    assert_eq!(
        error,
        Some(RecordError::Disk(std::io::ErrorKind::StorageFull))
    );
    assert_eq!(out.contents().len(), 44 + 32_000 + 1);
}

/// Um microfone mono que já tem tudo na fila, e só entrega o primeiro bloco
/// depois do aviso do teste.
pub struct Backlog {
    pub rate: u32,
    pub blocks: VecDeque<Vec<f32>>,
    pub go: Receiver<()>,
}

pub struct Once(pub Mutex<Option<Backlog>>);

impl Input for Once {
    fn open(&self, _: Option<&str>) -> Result<Box<dyn Stream>, InputError> {
        let backlog = self.0.lock().unwrap().take().ok_or(InputError::NoDevice)?;
        Ok(Box::new(backlog))
    }
}

impl Stream for Backlog {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn channels(&self) -> u16 {
        1
    }

    fn read(&mut self, _: Duration) -> Result<Vec<f32>, InputError> {
        // Depois do primeiro, o aviso já foi dado e o remetente sumiu.
        let _ = self.go.recv();
        Ok(self.blocks.pop_front().unwrap_or_default())
    }
}

#[test]
fn stopping_keeps_what_was_queued_and_a_low_rate_is_not_converted() {
    for rate in [8_000, 16_000] {
        let (go, gate) = channel();
        let backlog = Backlog {
            rate,
            blocks: vec![vec![0.5; rate as usize / 100]; 100].into(),
            go: gate,
        };
        let out = Memory::new(usize::MAX);
        let input = Arc::new(Once(Mutex::new(Some(backlog))));
        let recorder = Recorder::start(default_of(input), None, out.clone()).unwrap();
        recorder.stop();
        drop(go);
        let (_, duration, error) = finish(&recorder);
        assert_eq!(error, None);
        assert!(near(duration, 1.0), "{rate}: {duration:?}");
        let wav = out.contents();
        assert_eq!(wav[24..28], rate.to_le_bytes());
        assert_eq!(wav.len(), 44 + rate as usize * 2);
        assert!(wav[44..].chunks(2).all(|s| s == 16_384i16.to_le_bytes()));
    }
}
