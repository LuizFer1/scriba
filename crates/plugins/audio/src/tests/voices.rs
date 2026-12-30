//! A reunião separada por pessoa e por fala, com um modelo de vozes e um motor
//! de mentira.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::sides::{Lane, OTHERS, OWN, meeting, no_voices};
use crate::transcribe::{
    Engine, Event, Failure, Job, RATE, Said, Separator, Side, SoundFeed, Stop, Voiced, pieces,
    repeats, run,
};

const QUIET: f32 = 0.001;

/// O que o modelo de vozes marcou, em segundos.
fn marked(voices: &[(u8, f32, f32)]) -> Vec<Voiced> {
    let frame = |seconds: f32| (seconds * 50.) as usize;
    let of = |(voice, from, to): &(u8, f32, f32)| Voiced {
        voice: *voice,
        frames: frame(*from)..frame(*to),
    };
    voices.iter().map(of).collect()
}

/// Os trechos, em segundos, com o que o modelo marcou nos participantes.
#[track_caller]
fn assert_turns(own: &Lane, others: &Lane, voices: &[(u8, f32, f32)], wanted: &[(Side, f32, f32)]) {
    let levels = [own.levels(), others.levels()];
    let found: Vec<_> = pieces(&levels, Some(marked(voices)))
        .into_iter()
        .map(|piece| {
            let [from, to] = [piece.frames.start, piece.frames.end].map(|at| at as f32 / 50.);
            (piece.side, from, to)
        })
        .collect();
    // Cada ponta leva a margem duas vezes: na fala do canal e na da voz.
    let near = |a: f32, b: f32| (a - b).abs() < 0.45;
    let same = found.len() == wanted.len()
        && found
            .iter()
            .zip(wanted)
            .all(|(got, want)| got.0 == want.0 && near(got.1, want.1) && near(got.2, want.2));
    assert!(same, "{found:?}");
}

fn mute(seconds: f32) -> Lane {
    Lane::new(OWN, seconds, QUIET)
}

fn talk(seconds: f32) -> Lane {
    Lane::new(OTHERS, seconds, 0.)
}

#[test]
fn each_person_has_its_own_turns_numbered_as_they_come() {
    let others = talk(30.).speaks(1., 9., 0.2).speaks(9.5, 15., 0.2);
    let voices = [(4, 1., 5.), (2, 5., 9.), (4, 9.5, 12.), (4, 13., 15.)];
    let wanted = [
        (Side::Voice(1), 1., 5.),
        (Side::Voice(2), 5., 9.),
        // Uma pausa curta não parte a fala.
        (Side::Voice(1), 9.5, 15.),
    ];
    assert_turns(&mute(30.), &others, &voices, &wanted);
}

#[test]
fn a_word_over_someone_speaking_does_not_break_the_turn() {
    let others = talk(30.).speaks(1., 20., 0.2);
    let voices = [(0, 1., 8.), (1, 5., 5.6), (0, 8.5, 20.)];
    assert_turns(&mute(30.), &others, &voices, &[(Side::Voice(1), 1., 20.)]);
    // A mesma palavra, sozinha, é uma resposta.
    let others = talk(30.)
        .speaks(1., 4., 0.2)
        .speaks(5., 5.6, 0.2)
        .speaks(7., 9., 0.2);
    let voices = [(0, 1., 4.), (1, 5., 5.6), (0, 7., 9.)];
    let wanted = [
        (Side::Voice(1), 1., 4.),
        (Side::Voice(2), 5., 5.6),
        (Side::Voice(1), 7., 9.),
    ];
    assert_turns(&mute(30.), &others, &voices, &wanted);
}

#[test]
fn someone_inside_a_long_turn_does_not_break_it() {
    let others = talk(30.).speaks(1., 20., 0.2);
    // Três segundos ao mesmo tempo: os dois ficam.
    let voices = [(0, 1., 10.), (1, 5., 8.), (0, 11., 20.)];
    let wanted = [(Side::Voice(1), 1., 20.), (Side::Voice(2), 5., 8.)];
    assert_turns(&mute(30.), &others, &voices, &wanted);
}

#[test]
fn an_answer_of_mine_between_two_turns_separates_them() {
    let own = mute(30.).speaks(5.5, 6.2, 0.2);
    let others = talk(30.).speaks(1., 5., 0.2).speaks(6.7, 9., 0.2);
    let voices = [(0, 1., 5.), (0, 6.7, 9.)];
    let wanted = [
        (Side::Voice(1), 1., 5.),
        (Side::Own, 5.5, 6.2),
        (Side::Voice(1), 6.7, 9.),
    ];
    assert_turns(&own, &others, &voices, &wanted);
}

#[test]
fn speech_nobody_was_marked_in_is_not_lost() {
    // O modelo começou tarde, acabou cedo e, entre os dois, deixou um pedaço.
    let others = talk(40.).speaks(2., 12., 0.2).speaks(20., 23., 0.2);
    let voices = [(0, 3., 6.), (1, 7., 10.8)];
    let wanted = [
        (Side::Voice(1), 2., 6.5),
        (Side::Voice(2), 6.5, 12.),
        // Aqui não há voz por perto: é de alguém, não se sabe quem.
        (Side::Others, 20., 23.),
    ];
    assert_turns(&mute(40.), &others, &voices, &wanted);
}

#[test]
fn a_long_turn_goes_to_the_engine_in_parts() {
    let others = talk(90.).speaks(1., 31., 0.2).speaks(31.5, 80., 0.2);
    let levels = [mute(90.).levels(), others.levels()];
    let found = pieces(&levels, Some(marked(&[(0, 1., 80.)])));
    assert!(found.len() > 2, "{found:?}");
    assert!(found.iter().all(|piece| piece.frames.len() <= 35 * 50));
    assert!(
        found
            .windows(2)
            .all(|two| two[0].frames.end == two[1].frames.start)
    );
}

/// O modelo de vozes de mentira: lê tudo e marca o que o teste diz, ou falha.
struct Known(Result<Vec<Voiced>, Failure>);

impl Separator for Known {
    fn separate(&mut self, next: SoundFeed) -> Result<Vec<Voiced>, Stop> {
        let mut heard = 0;
        loop {
            let sound = next()?;
            if sound.is_empty() {
                break;
            }
            assert!(sound.len() <= 31 * RATE, "em pedaços pequenos");
            heard += sound.len();
        }
        assert!(heard > 0);
        Ok(self.0.clone()?)
    }
}

/// Diz o que está em `lines`, uma por trecho ouvido.
struct Script {
    lines: Vec<&'static str>,
    at: usize,
}

impl Engine for Script {
    fn hear(&mut self, _: &[f32]) -> Result<String, Failure> {
        self.at += 1;
        Ok(self.lines[self.at - 1].to_owned())
    }
}

fn job(audio: PathBuf, voices: bool) -> Job {
    Job {
        audio,
        model: "modelo-que-nao-existe.gguf".into(),
        language: "pt".into(),
        clean: false,
        voices: voices.then(|| "vozes-que-nao-existem.gguf".into()),
    }
}

fn transcribe(
    audio: PathBuf,
    voices: Option<Result<Vec<Voiced>, Failure>>,
    lines: &[&'static str],
) -> Vec<Event> {
    let mut events = Vec::new();
    let (separated, script) = (
        RefCell::new(voices),
        Script {
            lines: lines.to_vec(),
            at: 0,
        },
    );
    let job = job(audio, separated.borrow().is_some());
    let separator = |model: &Path| match separated.take() {
        Some(voices) => Ok(Box::new(Known(voices)) as Box<dyn Separator>),
        None => no_voices(model),
    };
    run(&job, |_| Ok(Box::new(script)), separator, &mut |event| {
        events.push(event);
        Ok(())
    })
    .unwrap();
    events
}

/// De quem, em que segundo o parágrafo começa, e o texto.
fn said(events: &[Event]) -> Vec<(Side, u64, &str)> {
    let said = events.iter().filter_map(|event| match event {
        Event::Said(Said {
            side, from, text, ..
        }) => Some((*side, from.as_secs(), text.as_str())),
        _ => None,
    });
    said.collect()
}

#[test]
fn the_voices_come_before_the_text_with_their_own_progress() {
    let dir = tempfile::tempdir().unwrap();
    let others = talk(70.).speaks(1.1, 5., 0.2).speaks(5.3, 9., 0.2);
    let audio = meeting(dir.path(), &mute(70.), &others);
    let voices = marked(&[(0, 1.1, 5.), (1, 5.3, 9.)]);
    let events = transcribe(audio, Some(Ok(voices)), &["Bom dia.", "Oi."]);
    let total = Duration::from_secs(70);
    let separating: Vec<_> = events
        .iter()
        .map_while(|event| match event {
            Event::Separating(heard, of) if *of == total => Some(*heard),
            _ => None,
        })
        .collect();
    assert_eq!(separating.first(), Some(&Duration::ZERO));
    assert!(
        separating.is_sorted() && separating.len() > 2,
        "{separating:?}"
    );
    assert_eq!(events[separating.len()], Event::Loaded(total));
    let wanted = [(Side::Voice(1), 0, "Bom dia."), (Side::Voice(2), 5, "Oi.")];
    assert_eq!(said(&events), wanted);
    assert_eq!(events.last(), Some(&Event::Done));
}

#[test]
fn a_meeting_whose_voices_fail_is_still_transcribed() {
    let dir = tempfile::tempdir().unwrap();
    let others = talk(20.).speaks(1.1, 5., 0.2);
    let audio = meeting(dir.path(), &mute(20.), &others);
    let failure = Failure::Engine("caiu".into());
    let events = transcribe(audio, Some(Err(failure)), &["Bom dia."]);
    assert!(events.contains(&Event::Unseparated), "{events:?}");
    assert_eq!(said(&events), [(Side::Others, 0, "Bom dia.")]);
    assert_eq!(events.last(), Some(&Event::Done));
}

#[test]
fn a_pause_or_the_end_of_a_sentence_after_a_minute_starts_a_paragraph() {
    let dir = tempfile::tempdir().unwrap();
    // Fala por 100 s, com uma pausa a cada 25; cala por 4 s e continua.
    let mut others = talk(130.);
    for at in 0..4 {
        let from = 1.1 + 25. * at as f32;
        others = others.speaks(from, from + 24.2, 0.2);
    }
    let audio = meeting(dir.path(), &mute(130.), &others.speaks(106., 110., 0.2));
    let lines = ["um", "dois.", "três, e", "quatro.", "cinco."];
    let events = transcribe(audio, None, &lines);
    let starts: Vec<_> = said(&events).iter().map(|(_, from, _)| *from).collect();
    // O terceiro passa de um minuto, mas o segundo acabou a frase; o quarto
    // continua a do terceiro; o quinto vem depois da pausa.
    assert_eq!(starts, [0, 0, 50, 50, 105], "{events:?}");
}

#[test]
fn what_the_microphone_heard_from_the_speakers_is_not_repeated() {
    let dir = tempfile::tempdir().unwrap();
    let own = mute(40.)
        .speaks(1.3, 6.2, 0.05)
        .speaks(12., 15., 0.2)
        .speaks(21., 24., 0.2);
    let others = talk(40.).speaks(1.1, 6., 0.2).speaks(20.5, 25., 0.2);
    let audio = meeting(dir.path(), &own, &others);
    let lines = [
        "A prova impressa fica para segunda.",
        "A prova expressa fica para segunda",
        "A prova impressa fica para segunda.",
        "Não muda nada no miolo.",
        "Eu falei outra coisa ao mesmo tempo.",
    ];
    let events = transcribe(audio, None, &lines);
    let said: Vec<_> = said(&events)
        .into_iter()
        .filter(|(.., text)| !text.is_empty())
        .collect();
    let wanted = [
        (Side::Others, 0, lines[0]),
        // Repetir depois é falar de novo.
        (Side::Own, 11, lines[2]),
        (Side::Others, 20, lines[3]),
        (Side::Own, 20, lines[4]),
    ];
    assert_eq!(said, wanted);
}

#[test]
fn a_copy_is_told_from_an_answer() {
    let long = "Então a gente fecha a capa hoje, isso, e manda para a gráfica amanhã cedo.";
    assert!(repeats("fecha a capa hoje isso e manda", long));
    assert!(repeats("a gente fecha a tampa hoje, isso", long));
    // Uma palavra solta aparece em qualquer fala comprida.
    assert!(!repeats("Isso.", long));
    assert!(repeats("Isso.", "Isso."));
    assert!(!repeats("Eu mando o orçamento na sexta.", long));
    assert!(!repeats("", long));
}
