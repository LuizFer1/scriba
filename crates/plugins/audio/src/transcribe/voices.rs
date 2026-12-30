//! Quem é quem entre os participantes: do que o modelo de vozes marcou, as falas
//! de cada um. Tudo se conta nos quadros de [`super::sides`].

use std::collections::HashMap;
use std::ops::Range;

use super::sides::{MARGIN, Piece, SECOND, Side};

/// Um trecho em que o modelo ouviu uma voz. Os de vozes diferentes se cruzam.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voiced {
    /// Como o modelo a chama.
    pub voice: u8,
    pub frames: Range<usize>,
}

/// As falas do que o modelo marcou, dado onde há fala no canal (`spoken`). As
/// vozes contam de 1, na ordem em que falaram.
pub fn turns(marked: Vec<Voiced>, spoken: &[Range<usize>]) -> Vec<Piece> {
    let (mut said, unknown) = stretch(marked, spoken);
    let long: Vec<Voiced> = said.iter().filter(|one| !one.is_short()).cloned().collect();
    said.retain(|one| !one.is_short() || !one.is_over(&long));
    said.sort_by_key(|one| one.frames.start);
    let mut numbers = HashMap::new();
    let named = said.into_iter().map(|one| {
        let next = u8::try_from(numbers.len() + 1).unwrap_or(u8::MAX);
        Piece {
            side: Side::Voice(*numbers.entry(one.voice).or_insert(next)),
            frames: one.frames,
        }
    });
    let mut found: Vec<Piece> = named.collect();
    found.extend(unknown.into_iter().map(|frames| Piece {
        side: Side::Others,
        frames,
    }));
    found
}

impl Voiced {
    /// Um "aham": menos de um segundo.
    fn is_short(&self) -> bool {
        self.frames.len() < SECOND
    }

    /// Se foi dito por cima de `others`: metade dele, ao menos.
    fn is_over(&self, others: &[Self]) -> bool {
        let shared = |other: &Self| {
            let start = self.frames.start.max(other.frames.start);
            self.frames.end.min(other.frames.end).saturating_sub(start)
        };
        let others = others.iter().filter(|other| other.voice != self.voice);
        others.map(shared).sum::<usize>() * 2 >= self.frames.len()
    }
}

/// O modelo corta as pontas das falas. O som que ele não marcou fica com a voz
/// ao lado e, entre duas, metade com cada uma. Devolve também a fala em que ele
/// não ouviu ninguém.
fn stretch(mut marked: Vec<Voiced>, spoken: &[Range<usize>]) -> (Vec<Voiced>, Vec<Range<usize>>) {
    marked.retain(|one| !one.frames.is_empty());
    marked.sort_by_key(|one| one.frames.start);
    let mut unknown = Vec::new();
    for speech in spoken {
        let touches = |one: &Voiced| one.frames.end > speech.start && one.frames.start < speech.end;
        let inside: Vec<usize> = (0..marked.len())
            .filter(|at| touches(&marked[*at]))
            .collect();
        let Some(first) = inside.first().copied() else {
            unknown.push(speech.clone());
            continue;
        };
        let start = &mut marked[first].frames.start;
        *start = speech.start.min(*start);
        // O que acaba mais tarde até aqui.
        let mut last = first;
        for &next in &inside[1..] {
            let (end, start) = (marked[last].frames.end, marked[next].frames.start);
            if start > end {
                let middle = end.midpoint(start);
                marked[last].frames.end = middle;
                marked[next].frames.start = middle;
            }
            if marked[next].frames.end > marked[last].frames.end {
                last = next;
            }
        }
        let end = &mut marked[last].frames.end;
        *end = speech.end.max(*end);
    }
    (marked, unknown)
}

/// Um pouco mais de som em volta das falas de cada voz, sem entrar na de outra.
/// O canal tem `length` quadros.
pub fn widen(pieces: &mut [Piece], length: usize) {
    let of_others = |piece: &&Piece| piece.side != Side::Own;
    let others: Vec<Range<usize>> = {
        let found = pieces.iter().filter(of_others);
        found.map(|piece| piece.frames.clone()).collect()
    };
    for piece in pieces.iter_mut().filter(|piece| piece.side != Side::Own) {
        let Range { start, end } = piece.frames;
        let before = others.iter().map(|one| one.end).filter(|at| *at <= start);
        let after = others.iter().map(|one| one.start).filter(|at| *at >= end);
        let (before, after) = (before.max().unwrap_or(0), after.min().unwrap_or(length));
        piece.frames.start = start.saturating_sub(MARGIN).max(before.midpoint(start));
        piece.frames.end = (end + MARGIN).min(end.midpoint(after)).min(length);
    }
}
