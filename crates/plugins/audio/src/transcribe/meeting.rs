//! A transcrição de uma reunião: um canal de cada vez, cortado nas pausas, na
//! ordem em que cada fala começou.

use std::collections::VecDeque;
use std::time::Duration;

use super::chunks::{RATE, energy, without_loops};
use super::echo::repeats;
use super::sides::{FRAME, GAP, Piece, SECOND, Side, pieces};
use super::sound::{Sound, time};
use super::worker::{Engine, Event, Failure, Listener, Said, Separator, Stop};
use crate::player::PlayError;

/// O motor não aceita um som muito curto, e um "sim" mal cabe nele: o que falta
/// é silêncio.
const SHORTEST: usize = RATE;
/// Quanto som vai de cada vez ao modelo de vozes.
const FED: usize = 30 * RATE;
/// Um parágrafo que passa disto acaba na próxima frase.
const PARAGRAPH: usize = 60 * SECOND;

/// O volume de cada quadro de cada lado.
#[derive(Default)]
struct Levels {
    held: [Vec<f32>; 2],
    levels: [Vec<f32>; 2],
}

impl Levels {
    /// Mais som dos dois lados; `ended` se é o último.
    fn hear(&mut self, sound: &[Vec<f32>; 2], ended: bool) {
        let sides = self.held.iter_mut().zip(&mut self.levels);
        for ((held, levels), sound) in sides.zip(sound) {
            held.extend(sound);
            let whole = match ended {
                true => held.len(),
                false => held.len() - held.len() % FRAME,
            };
            levels.extend(held[..whole].chunks(FRAME).map(energy));
            held.drain(..whole);
        }
    }
}

/// Os trechos de fala do áudio, que é lido inteiro.
pub fn find(mut sound: Sound) -> Result<Vec<Piece>, PlayError> {
    let mut levels = Levels::default();
    while !sound.ended {
        let mut block = [Vec::new(), Vec::new()];
        sound.read(&mut block)?;
        levels.hear(&block, sound.ended);
    }
    Ok(pieces(&levels.levels, None))
}

/// Como [`find`], com os outros separados por quem `load` traz. `None` se não
/// deu: a transcrição segue sem isso.
pub fn separate(
    mut sound: Sound,
    load: impl FnOnce() -> Result<Box<dyn Separator>, Failure>,
    total: Duration,
    tell: Listener,
) -> Result<Option<Vec<Piece>>, Stop> {
    tell(Event::Separating(Duration::ZERO, total)).map_err(Stop::Unheard)?;
    let (mut levels, mut fed) = (Levels::default(), 0);
    let mut next = || {
        // O pedaço anterior já foi ouvido.
        let heard = time(fed).min(total);
        tell(Event::Separating(heard, total)).map_err(Stop::Unheard)?;
        let mut block = [Vec::new(), Vec::new()];
        while !sound.ended && block[1].len() < FED {
            sound.read(&mut block)?;
        }
        levels.hear(&block, sound.ended);
        fed += block[1].len();
        let [_, others] = block;
        Ok(others)
    };
    let marked = match load() {
        Ok(mut separator) => separator.separate(&mut next),
        Err(failure) => Err(Stop::Failed(failure)),
    };
    match marked {
        Ok(marked) => Ok(Some(pieces(&levels.levels, Some(marked)))),
        // O áudio está bom: o problema é do modelo de vozes.
        Err(Stop::Failed(Failure::Model(_) | Failure::Engine(_) | Failure::Machine)) => {
            tell(Event::Unseparated).map_err(Stop::Unheard)?;
            Ok(None)
        }
        Err(stop) => Err(stop),
    }
}

/// Transcreve `found` com `engine`, lendo `sound` outra vez, do começo.
pub fn hear(
    sound: Sound,
    found: &[Piece],
    total: Duration,
    engine: &mut dyn Engine,
    tell: Listener,
) -> Result<(), Stop> {
    let mut reader = Reader {
        sound,
        held: [Vec::new(), Vec::new()],
        from: 0,
    };
    let mut script = Script::new(total);
    for (at, piece) in found.iter().enumerate() {
        let sound = reader.read(piece)?;
        let text = without_loops(&engine.hear(&sound)?);
        script.waiting.push_back((piece.clone(), text));
        let next = found
            .get(at + 1)
            .map_or(usize::MAX, |next| next.frames.start);
        while let Some(said) = script.ready(next) {
            tell(Event::Said(said)).map_err(Stop::Unheard)?;
        }
    }
    // Depois da última fala não há mais o que ouvir.
    tell(Event::Text(String::new(), total)).map_err(Stop::Unheard)
}

/// Um parágrafo em andamento.
struct Paragraph {
    side: Side,
    frames: std::ops::Range<usize>,
    /// O texto parou no fim de uma frase.
    ended: bool,
}

/// O que já se ouviu, a caminho da nota.
struct Script {
    total: Duration,
    /// À espera da vez, na ordem em que começaram.
    waiting: VecDeque<(Piece, String)>,
    /// O que os outros disseram, para reconhecer no microfone.
    others: Vec<(Piece, String)>,
    paragraph: Option<Paragraph>,
    until: Duration,
}

impl Script {
    fn new(total: Duration) -> Self {
        Self {
            total,
            waiting: VecDeque::new(),
            others: Vec::new(),
            paragraph: None,
            until: Duration::ZERO,
        }
    }

    /// A próxima fala, se já se sabe o que ela é: a do microfone espera tudo o
    /// que os outros disseram ao mesmo tempo. A que se vai ouvir começa em
    /// `next`.
    fn ready(&mut self, next: usize) -> Option<Said> {
        let (piece, _) = self.waiting.front()?;
        if piece.side == Side::Own && next < piece.frames.end {
            return None;
        }
        let (piece, mut text) = self.waiting.pop_front()?;
        if piece.side == Side::Own {
            if repeats(&text, &self.at_the_same_time(&piece)) {
                text.clear();
            }
        } else {
            self.others.push((piece.clone(), text.clone()));
        }
        let from = self.place(&piece, &text);
        // Os dois lados se cruzam: uma fala curta pode acabar antes da anterior.
        let end = time(piece.frames.end * FRAME);
        self.until = self.until.max(end).min(self.total);
        Some(Said {
            side: piece.side,
            from: time(from * FRAME),
            text,
            until: self.until,
        })
    }

    /// O que os outros disseram durante `own`, também o que ainda espera a vez.
    fn at_the_same_time(&self, own: &Piece) -> String {
        let waiting = self.waiting.iter().filter(|(one, _)| one.side != Side::Own);
        let all = self.others.iter().chain(waiting);
        let during = all.filter(|(one, _)| {
            one.frames.start < own.frames.end && one.frames.end > own.frames.start
        });
        let texts: Vec<&str> = during.map(|(_, text)| text.as_str()).collect();
        texts.join(" ")
    }

    /// Onde começa o parágrafo de `piece`: o que está em andamento, se é da mesma
    /// pessoa, veio logo e não é longo demais.
    fn place(&mut self, piece: &Piece, text: &str) -> usize {
        // Um som sem palavra não separa as falas de ninguém.
        let Some(last) = text.chars().next_back() else {
            return piece.frames.start;
        };
        let ended = matches!(last, '.' | '?' | '!' | '…' | '。' | '？' | '！');
        let goes_on = self.paragraph.as_mut().filter(|now| {
            let pause = piece.frames.start.saturating_sub(now.frames.end);
            let long = piece.frames.end.saturating_sub(now.frames.start) > PARAGRAPH;
            now.side == piece.side && pause <= GAP && !(long && now.ended)
        });
        if let Some(now) = goes_on {
            now.frames.end = now.frames.end.max(piece.frames.end);
            now.ended = ended;
            return now.frames.start;
        }
        self.paragraph = Some(Paragraph {
            side: piece.side,
            frames: piece.frames.clone(),
            ended,
        });
        piece.frames.start
    }
}

/// Os dois lados, do ponto `from` até onde já se leu.
struct Reader {
    sound: Sound,
    held: [Vec<f32>; 2],
    from: usize,
}

impl Reader {
    /// O som de `piece`, que não começa antes do anterior.
    fn read(&mut self, piece: &Piece) -> Result<Vec<f32>, Failure> {
        let (start, end) = (piece.frames.start * FRAME, piece.frames.end * FRAME);
        loop {
            // Uma pausa longa não se acumula na memória.
            let passed = (start - self.from).min(self.held[0].len());
            for side in &mut self.held {
                side.drain(..passed);
            }
            self.from += passed;
            if self.sound.ended || self.from + self.held[0].len() >= end {
                break;
            }
            self.sound.read(&mut self.held)?;
        }
        let side = match piece.side {
            Side::Own => &self.held[0],
            Side::Others | Side::Voice(_) => &self.held[1],
        };
        let mut sound = side[..(end - start).min(side.len())].to_vec();
        let missing = SHORTEST.saturating_sub(sound.len());
        sound.splice(..0, std::iter::repeat_n(0., missing / 2));
        sound.resize(sound.len().max(SHORTEST), 0.);
        Ok(sound)
    }
}
