//! Quem falou quando, numa reunião: os trechos de fala de cada canal, na ordem
//! em que começam. Aqui tudo se conta em quadros de 20 ms.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::chunks::{LONGEST, RATE, SHORTEST};

/// Amostras do motor em um quadro.
pub const FRAME: usize = RATE / 50;
const SECOND: usize = RATE / FRAME;
/// Um som mais curto que isto é um estalo ou uma tecla, e não fala.
const CLICK: usize = SECOND / 12;
/// Uma pausa menor que isto não separa duas falas.
const PAUSE: usize = SECOND * 3 / 5;
/// O que se guarda em volta de uma fala: as pontas são baixas demais para o
/// limiar.
const MARGIN: usize = SECOND / 5;
/// Falas seguidas do mesmo lado, com uma pausa de até isto, vão juntas ao motor:
/// com mais contexto, ele erra menos.
const GAP: usize = SECOND * 2;
/// O ruído de fundo se mede em trechos assim, cada um com os vizinhos.
const STRETCH: usize = 30 * SECOND;
/// Um em cada tantos quadros é só o ruído: as pausas de quem fala.
const BACKGROUND: usize = 10;
/// Quantas vezes a fala está acima do ruído (10 dB).
const ABOVE: f32 = 10.;
/// Abaixo desta média (-55 dB) não há voz, por mais quieto que seja o canal.
const QUIET: f32 = 3e-6;
/// Abaixo desta (-90 dB) o canal está mudo: não é o ruído dele.
const MUTE: f32 = 1e-9;

/// De quem é a voz.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Quem gravou, no microfone.
    Own,
    /// Os outros, no som do computador.
    Others,
}

/// Um trecho de fala de um lado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub side: Side,
    pub frames: Range<usize>,
}

/// Os trechos de fala, dado o volume de cada quadro de cada lado: a média dos
/// quadrados.
pub fn pieces([own, others]: &[Vec<f32>; 2]) -> Vec<Piece> {
    let of = |side, levels| {
        let spoken = spoken(levels).into_iter();
        spoken.map(move |frames| Piece { side, frames })
    };
    let mut found: Vec<Piece> = of(Side::Own, own).chain(of(Side::Others, others)).collect();
    found.sort_by_key(|piece| piece.frames.start);
    let mut joined: Vec<Piece> = Vec::with_capacity(found.len());
    for piece in found {
        match joined.last_mut() {
            Some(last) if last.takes(&piece) => last.frames.end = piece.frames.end,
            _ => joined.push(piece),
        }
    }
    joined
}

impl Piece {
    /// Se `next`, o próximo a começar entre os dois lados, cabe neste.
    fn takes(&self, next: &Self) -> bool {
        self.side == next.side
            && next.frames.start.saturating_sub(self.frames.end) <= GAP
            && next.frames.end - self.frames.start <= LONGEST / FRAME
    }
}

/// As falas de um canal, nenhuma maior do que o motor aceita.
fn spoken(levels: &[f32]) -> Vec<Range<usize>> {
    let limits = limits(levels);
    let is_voice = |at: usize| levels[at] > limits[at / STRETCH];
    let voiced: Vec<bool> = (0..levels.len()).map(is_voice).collect();
    let (mut found, mut at) = (Vec::<Range<usize>>::new(), 0);
    for run in voiced.chunk_by(|a, b| a == b) {
        let frames = at..at + run.len();
        at = frames.end;
        if !run[0] || run.len() < CLICK {
            continue;
        }
        match found.last_mut() {
            Some(last) if frames.start - last.end < PAUSE => last.end = frames.end,
            _ => found.push(frames),
        }
    }
    let whole = found.into_iter().map(|frames| {
        let end = (frames.end + MARGIN).min(levels.len());
        frames.start.saturating_sub(MARGIN)..end
    });
    whole.flat_map(|frames| split(levels, frames)).collect()
}

/// Acima de quanto é fala, em cada [`STRETCH`] do canal.
fn limits(levels: &[f32]) -> Vec<f32> {
    let starts = (0..levels.len()).step_by(STRETCH);
    let of = |at: usize| {
        let around = at.saturating_sub(STRETCH)..(at + 2 * STRETCH).min(levels.len());
        let heard = levels[around].iter().copied();
        let mut heard: Vec<f32> = heard.filter(|level| *level > MUTE).collect();
        if heard.is_empty() {
            return QUIET;
        }
        let rank = heard.len() / BACKGROUND;
        let (_, background, _) = heard.select_nth_unstable_by(rank, f32::total_cmp);
        (*background * ABOVE).max(QUIET)
    };
    starts.map(of).collect()
}

/// Corta uma fala longa demais nos momentos mais quietos dela.
fn split(levels: &[f32], mut frames: Range<usize>) -> Vec<Range<usize>> {
    const WINDOW: usize = SECOND / 5;
    let mut parts = Vec::new();
    while frames.len() > LONGEST / FRAME {
        let sum = |at: &usize| levels[*at..at + WINDOW].iter().sum::<f32>();
        let quietest = (frames.start + SHORTEST / FRAME..=frames.start + LONGEST / FRAME - WINDOW)
            .min_by(|a, b| sum(a).total_cmp(&sum(b)));
        let cut = quietest.map_or(frames.start + LONGEST / FRAME, |at| at + WINDOW / 2);
        parts.push(frames.start..cut);
        frames.start = cut;
    }
    parts.push(frames);
    parts
}
