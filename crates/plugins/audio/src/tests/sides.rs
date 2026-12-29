//! A transcrição de uma reunião, com um motor de mentira que reconhece cada lado
//! pelo tom da voz: ninguém aqui carrega um modelo.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::strength;
use crate::flac;
use crate::transcribe::{
    Engine, Event, Failure, Job, LONGEST, Piece, RATE, Separator, Side, pieces, run,
};
use crate::wav::WavWriter;

pub const OWN: f32 = 300.;
pub const OTHERS: f32 = 1_100.;

/// O som de um lado.
pub struct Lane {
    pub sound: Vec<f32>,
    pitch: f32,
}

impl Lane {
    /// `seconds` com um chiado de volume `noise`.
    pub fn new(pitch: f32, seconds: f32, noise: f32) -> Self {
        let mut seed = 7_u32;
        let hiss = (0..(seconds * RATE as f32) as usize).map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 32_768. - 1.
        });
        Self {
            sound: hiss.map(|sample| sample * noise).collect(),
            pitch,
        }
    }

    /// Fala entre `from` e `to`, com três sílabas por segundo.
    pub fn speaks(mut self, from: f32, to: f32, volume: f32) -> Self {
        let turn = 2. * std::f32::consts::PI / RATE as f32;
        let span = (from * RATE as f32) as usize..(to * RATE as f32) as usize;
        for (n, sample) in self.sound[span].iter_mut().enumerate() {
            let syllable = (turn * 1.5 * n as f32).sin().abs();
            *sample += (turn * self.pitch * n as f32).sin() * syllable * volume;
        }
        self
    }

    /// Um estalo de 30 ms a cada 200 ms, como o de um teclado.
    fn types(mut self, from: f32, to: f32) -> Self {
        let span = (from * RATE as f32) as usize..(to * RATE as f32) as usize;
        for (n, sample) in self.sound[span].iter_mut().enumerate() {
            if n % (RATE / 5) < RATE * 3 / 100 {
                *sample *= 60.;
            }
        }
        self
    }

    pub fn levels(&self) -> Vec<f32> {
        let level = |frame: &[f32]| frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32;
        self.sound.chunks(RATE / 50).map(level).collect()
    }
}

/// Os trechos, em segundos.
fn found(own: &Lane, others: &Lane) -> Vec<(Side, f32, f32)> {
    let seconds = |frame: usize| frame as f32 / 50.;
    let of = |Piece { side, frames }| (side, seconds(frames.start), seconds(frames.end));
    let pieces = pieces(&[own.levels(), others.levels()], None);
    pieces.into_iter().map(of).collect()
}

/// Se os trechos são estes, com até 0,3 s de folga em cada ponta.
#[track_caller]
fn assert_found(own: &Lane, others: &Lane, wanted: &[(Side, f32, f32)]) {
    let found = found(own, others);
    let same = found.len() == wanted.len()
        && found.iter().zip(wanted).all(|(got, want)| {
            got.0 == want.0 && (got.1 - want.1).abs() < 0.3 && (got.2 - want.2).abs() < 0.3
        });
    assert!(same, "{found:?}");
}

#[test]
fn pieces_come_in_the_order_they_start() {
    let own = Lane::new(OWN, 30., 0.001)
        .speaks(1., 3., 0.2)
        .speaks(12., 13., 0.2);
    // A segunda fala atravessa a do microfone.
    let others = Lane::new(OTHERS, 30., 0.)
        .speaks(5., 8., 0.2)
        .speaks(10., 20., 0.2);
    let wanted = [
        (Side::Own, 1., 3.),
        (Side::Others, 5., 20.),
        (Side::Own, 12., 13.),
    ];
    // As duas dos participantes, com 2 s no meio e ninguém falando, vão juntas.
    assert_found(&own, &others, &wanted);
}

#[test]
fn a_voice_in_between_or_a_long_pause_separates() {
    let own = Lane::new(OWN, 40., 0.001).speaks(6.5, 7., 0.2);
    let others = Lane::new(OTHERS, 40., 0.)
        .speaks(5., 6., 0.2)
        .speaks(7.5, 9., 0.2)
        .speaks(20., 22., 0.2);
    let wanted = [
        (Side::Others, 5., 6.),
        (Side::Own, 6.5, 7.),
        (Side::Others, 7.5, 9.),
        (Side::Others, 20., 22.),
    ];
    assert_found(&own, &others, &wanted);
}

#[test]
fn the_hiss_of_a_microphone_is_not_speech() {
    let others = Lane::new(OTHERS, 120., 0.).speaks(10., 12., 0.2);
    let only_others = [(Side::Others, 10., 12.)];
    // De -65 dB a -35 dB, todo o tempo.
    for noise in [0.001, 0.005, 0.03] {
        let own = Lane::new(OWN, 120., noise);
        assert_found(&own, &others, &only_others);
        // Acima dele, a voz é ouvida.
        let own = own.speaks(60., 63., noise * 15.);
        let wanted = [(Side::Others, 10., 12.), (Side::Own, 60., 63.)];
        assert_found(&own, &others, &wanted);
    }
}

#[test]
fn typing_is_not_speech() {
    let own = Lane::new(OWN, 60., 0.001).types(5., 40.);
    assert_found(&own, &Lane::new(OTHERS, 60., 0.), &[]);
}

#[test]
fn a_long_talk_is_cut_where_it_is_quiet() {
    let others = Lane::new(OTHERS, 100., 0.)
        .speaks(1., 28., 0.2)
        // Uma pausa de 0,4 s: curta para separar, boa para cortar.
        .speaks(28.4, 90., 0.2);
    let found = found(&Lane::new(OWN, 100., 0.001), &others);
    let longest = LONGEST as f32 / RATE as f32;
    assert!(found.iter().all(|(_, from, to)| to - from <= longest));
    assert!((28.0..28.4).contains(&found[0].2), "{found:?}");
    // Nada se perde nos cortes.
    assert!(found.windows(2).all(|two| two[0].2 == two[1].1));
    assert!((found.last().unwrap().2 - 90.).abs() < 0.3, "{found:?}");
}

/// Diz de quem é a voz que ouve; falha a partir do trecho `breaks`.
struct Ear {
    heard: Arc<Mutex<Vec<usize>>>,
    breaks: usize,
}

impl Engine for Ear {
    fn hear(&mut self, sound: &[f32]) -> Result<String, Failure> {
        let mut heard = self.heard.lock().unwrap();
        if heard.len() == self.breaks {
            return Err(Failure::Engine("caiu".into()));
        }
        heard.push(sound.len());
        let [own, others] = [OWN, OTHERS].map(|pitch| strength(sound, RATE as u32, pitch));
        assert!(own.max(others) > 10. * own.min(others), "{own} {others}");
        Ok(if own > others { "eu" } else { "eles" }.to_owned())
    }
}

/// O FLAC de uma reunião com os dois lados.
pub fn meeting(dir: &Path, own: &Lane, others: &Lane) -> PathBuf {
    let (wav, dest) = (dir.join("a.wav"), dir.join("a.flac"));
    let both = own.sound.iter().zip(&others.sound);
    let samples: Vec<i16> = both
        .flat_map(|(a, b)| [*a, *b])
        .map(|sample| (sample * 32_767.) as i16)
        .collect();
    let mut out = WavWriter::new(std::fs::File::create(&wav).unwrap(), 16_000, 2).unwrap();
    out.write(&samples).unwrap();
    out.update_header().unwrap();
    flac::encode(&wav, &dest).unwrap();
    dest
}

/// Um áudio que não pede a separação das vozes.
pub fn no_voices(_: &Path) -> Result<Box<dyn Separator>, Failure> {
    panic!("não devia carregar o modelo de vozes")
}

/// O que foi dito, e o tamanho do que o motor ouviu.
fn transcribe(audio: PathBuf, breaks: usize) -> (Vec<Event>, Vec<usize>) {
    let job = Job {
        audio,
        model: "modelo-que-nao-existe.gguf".into(),
        language: "pt".into(),
        clean: false,
        voices: None,
    };
    let (heard, mut events) = (Arc::<Mutex<Vec<usize>>>::default(), Vec::new());
    let engine = Ear {
        heard: heard.clone(),
        breaks,
    };
    run(&job, |_| Ok(Box::new(engine)), no_voices, &mut |event| {
        events.push(event);
        Ok(())
    })
    .unwrap();
    let heard = heard.lock().unwrap().clone();
    (events, heard)
}

/// As falas, e até onde o áudio tinha sido ouvido em cada uma.
fn said(events: &[Event]) -> Vec<(Side, &str, f64)> {
    let said = events.iter().filter_map(|event| match event {
        Event::Said(said) => Some((said.side, said.text.as_str(), said.until.as_secs_f64())),
        _ => None,
    });
    said.collect()
}

#[test]
fn each_side_is_heard_alone_and_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let own = Lane::new(OWN, 30., 0.001)
        .speaks(1., 3., 0.2)
        .speaks(12., 13., 0.2);
    let others = Lane::new(OTHERS, 30., 0.).speaks(5., 20., 0.2);
    let audio = meeting(dir.path(), &own, &others);
    let (events, _) = transcribe(audio, usize::MAX);
    let total = Duration::from_secs(30);
    assert_eq!(events[0], Event::Loaded(total));
    let said = said(&events);
    let sides: Vec<_> = said.iter().map(|(side, text, _)| (*side, *text)).collect();
    let wanted = [(Side::Own, "eu"), (Side::Others, "eles"), (Side::Own, "eu")];
    assert_eq!(sides, wanted);
    // A fala curta acaba antes da que ela atravessa: o progresso não volta.
    assert!(said.is_sorted_by(|a, b| a.2 <= b.2), "{said:?}");
    let end = [Event::Text(String::new(), total), Event::Done];
    assert_eq!(events[events.len() - 2..], end);
}

#[test]
fn a_short_answer_reaches_the_engine_with_enough_sound() {
    let dir = tempfile::tempdir().unwrap();
    // Um "sim" no começo, um no meio e um no fim, de 0,15 s.
    let own = Lane::new(OWN, 20., 0.001)
        .speaks(0.1, 0.25, 0.3)
        .speaks(10., 10.15, 0.3)
        .speaks(19.8, 19.95, 0.3);
    let audio = meeting(dir.path(), &own, &Lane::new(OTHERS, 20., 0.));
    let (events, heard) = transcribe(audio, usize::MAX);
    assert_eq!(said(&events).len(), 3, "{events:?}");
    assert!(heard.iter().all(|size| *size == RATE), "{heard:?}");
}

#[test]
fn a_meeting_where_nobody_speaks_has_no_text() {
    let dir = tempfile::tempdir().unwrap();
    let (own, others) = (Lane::new(OWN, 10., 0.003), Lane::new(OTHERS, 10., 0.));
    let audio = meeting(dir.path(), &own, &others);
    let (events, heard) = transcribe(audio, usize::MAX);
    let total = Duration::from_secs(10);
    let wanted = [
        Event::Loaded(total),
        Event::Text(String::new(), total),
        Event::Done,
    ];
    assert_eq!(events, wanted);
    assert!(heard.is_empty());
}

#[test]
fn a_failure_in_the_middle_of_a_meeting_keeps_what_came_before() {
    let dir = tempfile::tempdir().unwrap();
    let own = Lane::new(OWN, 20., 0.001).speaks(1., 3., 0.2);
    let others = Lane::new(OTHERS, 20., 0.).speaks(5., 8., 0.2);
    let audio = meeting(dir.path(), &own, &others);
    let (events, _) = transcribe(audio, 1);
    assert_eq!(said(&events).len(), 1);
    let failed = Event::Failed(Failure::Engine("caiu".into()));
    assert_eq!(events.last(), Some(&failed));
}

#[test]
fn a_meeting_stops_when_nobody_listens() {
    let dir = tempfile::tempdir().unwrap();
    let own = Lane::new(OWN, 20., 0.001).speaks(1., 3., 0.2);
    let others = Lane::new(OTHERS, 20., 0.).speaks(5., 8., 0.2);
    let job = Job {
        audio: meeting(dir.path(), &own, &others),
        model: "x".into(),
        language: "pt".into(),
        clean: false,
        voices: None,
    };
    let heard = Arc::<Mutex<Vec<usize>>>::default();
    let engine = Ear {
        heard: heard.clone(),
        breaks: usize::MAX,
    };
    let mut tell = |event| match event {
        Event::Said(..) => Err(io::ErrorKind::BrokenPipe.into()),
        _ => Ok(()),
    };
    let end = run(&job, |_| Ok(Box::new(engine)), no_voices, &mut tell);
    assert_eq!(end.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(heard.lock().unwrap().len(), 1);
}
