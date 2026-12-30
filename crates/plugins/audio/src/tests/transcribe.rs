//! O motor daqui é de mentira: nenhum teste baixa ou carrega um modelo.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::sides::no_voices;
use crate::transcribe::{
    Engine, Event, Failure, Job, LONGEST, Process, RATE, Transcriber, append, cut, is_silent,
    listen, run, without_loops,
};

fn seconds(n: f32) -> usize {
    (n * RATE as f32) as usize
}

/// Fala contínua, menos nos intervalos `quiet`, em segundos.
fn speech(length: f32, quiet: &[(f32, f32)]) -> Vec<f32> {
    let mut sound: Vec<f32> = (0..seconds(length))
        .map(|n| (n as f32 * 0.3).sin() * 0.3)
        .collect();
    for (from, to) in quiet {
        sound[seconds(*from)..seconds(*to)].fill(0.);
    }
    sound
}

#[test]
fn cuts_in_the_quietest_moment() {
    let at = cut(&speech(60., &[(5., 6.), (27., 27.5), (50., 51.)]));
    assert!((seconds(27.)..seconds(27.5)).contains(&at), "{at}");
    // Sem silêncio, ainda corta entre os dois limites.
    let at = cut(&speech(60., &[]));
    assert!((seconds(20.)..=LONGEST).contains(&at), "{at}");
    for short in [0., 1., 35.] {
        assert_eq!(cut(&speech(short, &[])), seconds(short), "cabe inteiro");
    }
}

#[test]
fn knows_silence_from_a_low_voice() {
    assert!(is_silent(&speech(5., &[(0., 5.)])));
    assert!(is_silent(&[]));
    let low: Vec<f32> = speech(5., &[(0., 4.)]).iter().map(|s| s * 0.02).collect();
    assert!(!is_silent(&low), "um segundo de voz baixa no fim");
}

#[test]
fn drops_what_the_model_repeats_in_a_loop() {
    let loops = "E aí. O que aconteceu? O que aconteceu? O que aconteceu? \
                 O que aconteceu? O que aconteceu? O que aconteceu? O que";
    assert_eq!(without_loops(loops), "E aí. O que aconteceu? O que");
    assert_eq!(without_loops(&"sei, ".repeat(90)), "sei,");
    for speech in ["não, não, não, não, não!", "", "um dois um dois um dois"] {
        assert_eq!(without_loops(speech), speech, "é fala");
    }
}

#[test]
fn a_block_that_ends_a_sentence_ends_the_paragraph() {
    let mut all = String::new();
    for text in [
        "",
        "Primeira frase.",
        "Segunda, que",
        "continua...",
        "",
        "e acaba.",
        "Fim.",
    ] {
        append(&mut all, text);
    }
    assert_eq!(
        all,
        "Primeira frase.\n\nSegunda, que continua... e acaba.\n\nFim."
    );
}

/// Diz o tamanho de cada bloco que ouve; falha a partir do bloco `breaks`.
struct Deaf {
    heard: Arc<Mutex<Vec<usize>>>,
    breaks: usize,
}

impl Engine for Deaf {
    fn hear(&mut self, sound: &[f32]) -> Result<String, Failure> {
        let mut heard = self.heard.lock().unwrap();
        if heard.len() == self.breaks {
            return Err(Failure::Engine("caiu".into()));
        }
        heard.push(sound.len());
        Ok(format!("Bloco {}.", heard.len()))
    }
}

fn job(audio: &Path) -> Job {
    Job {
        audio: audio.to_owned(),
        model: PathBuf::from("modelo-que-nao-existe.gguf"),
        language: "pt".into(),
        clean: false,
        voices: None,
    }
}

/// Transcreve `audio` e devolve o que foi dito e o tamanho dos blocos ouvidos.
fn transcribe(audio: &Path, breaks: usize) -> (Vec<Event>, Vec<usize>) {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (mut events, engine) = (
        Vec::new(),
        Deaf {
            heard: heard.clone(),
            breaks,
        },
    );
    run(
        &job(audio),
        |_| Ok(Box::new(engine)),
        no_voices,
        &mut |event| {
            events.push(event);
            Ok(())
        },
    )
    .unwrap();
    let heard = heard.lock().unwrap().clone();
    (events, heard)
}

/// Um WAV de 16 bits, mono, a 8 kHz: o motor recebe o dobro de amostras.
fn wav(path: &Path, sound: &[f32]) {
    let data: Vec<u8> = sound
        .iter()
        .step_by(2)
        .flat_map(|sample| ((sample * 32767.) as i16).to_le_bytes())
        .collect();
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + data.len() as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(8000u32.to_le_bytes());
    bytes.extend(16000u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn hears_a_long_audio_in_blocks_and_skips_the_silence() {
    let home = tempfile::tempdir().unwrap();
    let audio = home.path().join("longo.wav");
    // Fala, 40 s mudos (um bloco inteiro cabe neles) e fala outra vez.
    wav(&audio, &speech(100., &[(25., 65.)]));
    let (events, heard) = transcribe(&audio, usize::MAX);

    assert_eq!(events[0], Event::Loaded(Duration::from_secs(100)));
    assert_eq!(events.last(), Some(&Event::Done));
    let texts: Vec<(&str, f64)> = events
        .iter()
        .filter_map(|event| match event {
            Event::Text(text, until) => Some((text.as_str(), until.as_secs_f64())),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|(text, _)| text.is_empty()), "{texts:?}");
    assert!(texts.is_sorted_by(|a, b| a.1 < b.1), "{texts:?}");
    assert!((texts.last().unwrap().1 - 100.).abs() < 0.1, "{texts:?}");
    assert_eq!(heard.len() + 1, texts.len(), "o bloco mudo não foi ouvido");
    assert!(heard.iter().all(|size| *size <= LONGEST), "{heard:?}");
}

#[test]
fn a_failure_in_the_middle_keeps_what_came_before() {
    let home = tempfile::tempdir().unwrap();
    let audio = home.path().join("longo.wav");
    wav(&audio, &speech(80., &[]));
    let (events, _) = transcribe(&audio, 1);
    let [
        Event::Loaded(_),
        Event::Text(text, _),
        Event::Failed(failure),
    ] = events.as_slice()
    else {
        panic!("{events:?}");
    };
    assert_eq!(text, "Bloco 1.");
    assert_eq!(*failure, Failure::Engine("caiu".into()));
}

#[test]
fn every_format_the_player_opens_is_heard() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for name in [
        "tone.wav",
        "tone.flac",
        "tone.mp3",
        "tone.ogg",
        "tone.m4a",
        "headerless.mp3",
    ] {
        let (events, heard) = transcribe(&folder.join(name), usize::MAX);
        assert_eq!(events.last(), Some(&Event::Done), "{name}");
        let Event::Loaded(total) = events[0] else {
            panic!("{name}: {events:?}");
        };
        let heard = heard.iter().sum::<usize>() as f64 / RATE as f64;
        assert!(
            (heard - total.as_secs_f64()).abs() < 0.2,
            "{name}: {heard} de {total:?}"
        );
    }
}

#[test]
fn a_missing_or_broken_audio_does_not_load_the_model() {
    let home = tempfile::tempdir().unwrap();
    let broken = home.path().join("estragado.mp3");
    std::fs::write(&broken, b"isto nao e som").unwrap();
    for audio in [home.path().join("sumiu.wav"), broken] {
        let mut events = Vec::new();
        run(
            &job(&audio),
            |_| panic!("não devia carregar"),
            no_voices,
            &mut |event| {
                events.push(event);
                Ok(())
            },
        )
        .unwrap();
        let [Event::Failed(Failure::Audio(_))] = events.as_slice() else {
            panic!("{events:?}");
        };
    }
}

#[test]
fn stops_when_nobody_listens() {
    let home = tempfile::tempdir().unwrap();
    let audio = home.path().join("longo.wav");
    wav(&audio, &speech(80., &[]));
    let engine = Deaf {
        heard: Arc::default(),
        breaks: usize::MAX,
    };
    let heard = engine.heard.clone();
    let end = run(
        &job(&audio),
        |_| Ok(Box::new(engine)),
        no_voices,
        &mut |event| match event {
            Event::Text(..) => Err(io::ErrorKind::BrokenPipe.into()),
            _ => Ok(()),
        },
    );
    assert_eq!(end.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(heard.lock().unwrap().len(), 1);
}

/// O que se entende da saída de um processo, até ele acabar.
fn said(output: &str) -> Vec<Event> {
    let mut events = Vec::new();
    listen(output.as_bytes(), |event| events.push(event));
    events
}

#[test]
fn a_process_that_ends_without_saying_so_is_a_failure() {
    let lost = Event::Failed(Failure::Lost);
    let line = serde_json::to_string(&Event::Text("Oi.".into(), Duration::from_secs(3))).unwrap();
    let text = Event::Text("Oi.".into(), Duration::from_secs(3));
    // O que o motor escrever na saída não é resposta, nem uma linha partida.
    let cut = format!("aviso do motor\n{line}\n{{\"text\":[\"Met");
    assert_eq!(said(&cut), [text, lost]);
    assert_eq!(said(""), [Event::Failed(Failure::Lost)]);
    assert_eq!(said("\"done\"\n"), [Event::Done]);
}

#[test]
fn a_program_that_does_not_exist_does_not_start() {
    let process = Process::new("programa-que-nao-existe".into());
    let error = process.start(&job(Path::new("qualquer.wav"))).err();
    assert_eq!(error.unwrap().kind(), io::ErrorKind::NotFound);
}
