//! A transcrição de uma reunião: um canal de cada vez, cortado nas pausas, na
//! ordem em que cada fala começou.

use std::time::Duration;

use super::chunks::{RATE, energy, without_loops};
use super::sides::{FRAME, Piece, Side, pieces};
use super::sound::{Sound, time};
use super::worker::{Engine, Event, Failure, Listener, Stop};
use crate::player::PlayError;

/// O motor não aceita um som muito curto, e um "sim" mal cabe nele: o que falta
/// é silêncio.
const SHORTEST: usize = RATE;

/// Os trechos de fala do áudio, que é lido inteiro.
pub fn find(sound: &mut Sound) -> Result<Vec<Piece>, PlayError> {
    let mut levels = [Vec::new(), Vec::new()];
    let mut held = [Vec::new(), Vec::new()];
    while !sound.ended {
        sound.read(&mut held)?;
        for (held, levels) in held.iter_mut().zip(&mut levels) {
            let whole = match sound.ended {
                true => held.len(),
                false => held.len() - held.len() % FRAME,
            };
            levels.extend(held[..whole].chunks(FRAME).map(energy));
            held.drain(..whole);
        }
    }
    Ok(pieces(&levels))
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
    // Os dois lados se cruzam: uma fala curta pode acabar antes da anterior.
    let mut until = Duration::ZERO;
    for piece in found {
        let sound = reader.read(piece)?;
        let text = without_loops(&engine.hear(&sound)?);
        until = until.max(time(piece.frames.end * FRAME)).min(total);
        tell(Event::Said(piece.side, text, until)).map_err(Stop::Unheard)?;
    }
    // Depois da última fala não há mais o que ouvir.
    tell(Event::Text(String::new(), total)).map_err(Stop::Unheard)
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
            Side::Others => &self.held[1],
        };
        let mut sound = side[..(end - start).min(side.len())].to_vec();
        let missing = SHORTEST.saturating_sub(sound.len());
        sound.splice(..0, std::iter::repeat_n(0., missing / 2));
        sound.resize(sound.len().max(SHORTEST), 0.);
        Ok(sound)
    }
}
