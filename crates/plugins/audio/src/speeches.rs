//! As falas de uma reunião no texto da nota: `**nome** (0:12): …`, uma por
//! parágrafo, abaixo do áudio. Reconhecem-se pela forma, e não pelo nome: a
//! pessoa já pode ter trocado.

use std::ops::Range;
use std::time::Duration;

use crate::blocks::is_audio_name;
use crate::labels::time;

/// Uma fala, com as posições no texto da nota.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Speech {
    /// O nome, sem os asteriscos.
    pub name: Range<usize>,
    /// Onde começa, no áudio.
    pub at: Duration,
    /// O que foi dito.
    pub said: Range<usize>,
}

/// Quem fala numa transcrição.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Voice {
    pub name: String,
    pub speeches: usize,
    /// O trecho mais longo, para reconhecer a voz; sem fim se é o último.
    pub sample: (Duration, Option<Duration>),
}

/// O começo de uma fala: `**nome** (0:12): `.
pub(crate) fn opening(name: &str, at: Duration) -> String {
    format!("**{name}** ({}): ", time(at))
}

/// As falas da transcrição que começa em `from`, logo abaixo do áudio. Ela acaba
/// onde o tempo volta: ali começa outra.
pub(crate) fn speeches(note: &str, from: usize) -> Vec<Speech> {
    let mut found: Vec<Speech> = Vec::new();
    let mut at = from;
    for line in note.get(from..).unwrap_or_default().split_inclusive('\n') {
        let start = at;
        at += line.len();
        // Outro áudio tem as falas dele.
        if embeds_audio(line) {
            break;
        }
        let Some(speech) = read(line, start) else {
            continue;
        };
        if found.last().is_some_and(|last| speech.at < last.at) {
            break;
        }
        found.push(speech);
    }
    found
}

fn embeds_audio(line: &str) -> bool {
    let target = |embed: &str| embed.split([']', '|', '#']).next().map(str::to_owned);
    let mut targets = line.split("![[").skip(1).filter_map(target);
    targets.any(|target| is_audio_name(target.trim()))
}

/// A fala que a linha `line`, na posição `start`, abre.
fn read(line: &str, start: usize) -> Option<Speech> {
    let rest = line.strip_prefix("**")?;
    let (name, rest) = rest.split_once("** (")?;
    let (written, said) = rest.split_once("):")?;
    if name.trim().is_empty() || name.contains('*') {
        return None;
    }
    let at = parse(written)?;
    let name = start + 2..start + 2 + name.len();
    let end = start + line.trim_end().len();
    let said = start + line.len() - said.trim_start().len();
    Some(Speech {
        name,
        at,
        said: said.min(end)..end,
    })
}

/// O contrário de [`time`].
fn parse(written: &str) -> Option<Duration> {
    let parts = written.split(':').map(|part| part.parse::<u32>().ok());
    let parts: Vec<u32> = parts.collect::<Option<_>>()?;
    let (hours, minutes, seconds) = match parts[..] {
        [minutes, seconds] => (0, minutes, seconds),
        [hours, minutes, seconds] => (hours, minutes, seconds),
        _ => return None,
    };
    let total = u64::from(hours) * 3600 + u64::from(minutes) * 60 + u64::from(seconds);
    let at = Duration::from_secs(total);
    (time(at) == written).then_some(at)
}

/// Quem fala em `speeches`, na ordem em que aparece.
pub(crate) fn voices(note: &str, speeches: &[Speech]) -> Vec<Voice> {
    let mut found: Vec<(Voice, usize)> = Vec::new();
    for (at, speech) in speeches.iter().enumerate() {
        let (name, length) = (&note[speech.name.clone()], speech.said.len());
        let sample = (speech.at, speeches.get(at + 1).map(|next| next.at));
        match found.iter_mut().find(|(voice, _)| voice.name == name) {
            Some((voice, longest)) => {
                voice.speeches += 1;
                if length > *longest {
                    (voice.sample, *longest) = (sample, length);
                }
            }
            None => {
                let voice = Voice {
                    name: name.to_owned(),
                    speeches: 1,
                    sample,
                };
                found.push((voice, length));
            }
        }
    }
    found.into_iter().map(|(voice, _)| voice).collect()
}

/// `typed` como nome: numa linha, sem o que partiria o negrito. `None` se não
/// sobra nada.
pub(crate) fn clean(typed: &str) -> Option<String> {
    let words = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = words.replace('*', "").trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// O que mudar no texto para cada nome de `names` virar o outro, na ordem do
/// texto. Dois nomes que viram o mesmo passam a ser uma pessoa só.
pub(crate) fn rename(
    note: &str,
    speeches: &[Speech],
    names: &[(String, String)],
) -> Vec<(Range<usize>, String)> {
    let change = |speech: &Speech| {
        let old = &note[speech.name.clone()];
        let (_, new) = names.iter().find(|(name, _)| name == old)?;
        (new != old).then(|| (speech.name.clone(), new.clone()))
    };
    speeches.iter().filter_map(change).collect()
}

/// A fala em que `cursor` está, em qualquer transcrição da nota.
pub(crate) fn speech_at(note: &str, cursor: usize) -> Option<Speech> {
    let start = note.get(..cursor)?.rfind('\n').map_or(0, |at| at + 1);
    let line = note[start..].split_inclusive('\n').next()?;
    read(line, start)
}
