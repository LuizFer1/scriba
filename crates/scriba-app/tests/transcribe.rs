//! O processo que transcreve, com o executável de verdade e sem modelo: o que
//! dá errado antes de o motor ouvir alguma coisa.

use std::path::{Path, PathBuf};

use scriba_plugin_audio::transcribe::{
    Event, Failure, Job, Process, Transcriber as _, can_transcribe,
};

/// Tudo o que o processo diz de `audio`, com um modelo que não existe.
fn said(audio: &Path) -> Vec<Event> {
    let process = Process::new(PathBuf::from(env!("CARGO_BIN_EXE_scriba")));
    let job = Job {
        audio: audio.to_owned(),
        model: std::env::temp_dir().join("modelo-que-nao-existe.gguf"),
        language: "pt".into(),
        clean: false,
        voices: None,
    };
    let running = process.start(&job).unwrap();
    let mut events = Vec::new();
    while let Ok(event) = running.events.recv_blocking() {
        events.push(event);
    }
    events
}

#[test]
fn a_missing_audio_is_told_by_the_process() {
    let events = said(Path::new("audio-que-nao-existe.wav"));
    let [Event::Failed(Failure::Audio(_))] = events.as_slice() else {
        panic!("{events:?}");
    };
}

#[test]
fn a_missing_model_is_told_by_the_engine() {
    let fixtures = "../plugins/audio/tests/fixtures/tone.wav";
    let events = said(&Path::new(env!("CARGO_MANIFEST_DIR")).join(fixtures));
    match events.as_slice() {
        [Event::Failed(Failure::Model(_))] => assert!(can_transcribe()),
        [Event::Failed(Failure::Machine)] => assert!(!can_transcribe()),
        _ => panic!("{events:?}"),
    }
}
