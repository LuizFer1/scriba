//! Muda a taxa em blocos, com um filtro polifásico exato (janela de
//! Blackman). O conversor do `rodio` não filtra: agudos voltam como ruído.

use std::f32::consts::PI;

/// Passagens por zero de cada lado do filtro, na menor das duas taxas.
const HALF: usize = 48;

pub struct Resampler {
    up: usize,
    down: usize,
    /// Uma linha de pesos por fase.
    taps: Vec<Vec<f32>>,
    reach: usize,
    /// Entrada que ainda será usada; a primeira é a de índice `first`.
    held: Vec<f32>,
    first: usize,
    made: usize,
}

impl Resampler {
    /// As duas taxas são maiores que zero.
    pub fn new(from: usize, to: usize) -> Self {
        let (mut a, mut b) = (from, to);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let (up, down) = (to / a, from / a);
        // Ao subir a taxa, o que passa é o que a entrada tem: o resto seriam
        // cópias espelhadas da voz.
        let lower = from.min(to) as f32;
        let cut = 0.46 * lower / from as f32;
        let half = HALF as f32 * from as f32 / lower;
        let reach = half.ceil() as usize;
        let taps = (0..up)
            .map(|phase| weights(phase as f32 / up as f32, cut, half, reach))
            .collect();
        Self {
            up,
            down,
            taps,
            reach,
            held: Vec::new(),
            first: 0,
            made: 0,
        }
    }

    /// As amostras de saída que já dá para calcular com o que chegou.
    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        self.held.extend_from_slice(input);
        let end = self.first + self.held.len();
        let mut out = Vec::new();
        while self.made * self.down / self.up + self.reach < end {
            out.push(self.sample(self.made));
            self.made += 1;
        }
        let needed = (self.made * self.down / self.up).saturating_sub(self.reach);
        let used = needed.saturating_sub(self.first).min(self.held.len());
        self.held.drain(..used);
        self.first += used;
        out
    }

    /// O fim do som, contando como silêncio o que viria depois.
    pub fn finish(&mut self) -> Vec<f32> {
        let total = (self.first + self.held.len()) * self.up / self.down;
        let out = (self.made..total).map(|i| self.sample(i)).collect();
        self.made = self.made.max(total);
        out
    }

    fn sample(&self, index: usize) -> f32 {
        let at = index * self.down;
        let center = at / self.up;
        let Some(weights) = self.taps.get(at % self.up) else {
            return 0.;
        };
        weights
            .iter()
            .enumerate()
            .map(|(k, weight)| {
                (center + k)
                    .checked_sub(self.reach + self.first)
                    .and_then(|at| self.held.get(at))
                    .map_or(0., |sample| sample * weight)
            })
            .sum()
    }
}

/// Os pesos da fase deslocada `shift` amostras de entrada, somando 1.
fn weights(shift: f32, cut: f32, half: f32, reach: usize) -> Vec<f32> {
    let reach = reach as isize;
    let mut weights: Vec<f32> = (-reach..=reach)
        .map(|n| {
            let x = n as f32 - shift;
            if x.abs() >= half {
                return 0.;
            }
            let sinc = if x.abs() < 1e-6 {
                2. * cut
            } else {
                (2. * PI * cut * x).sin() / (PI * x)
            };
            let at = (x + half) / (2. * half);
            sinc * (0.42 - 0.5 * (2. * PI * at).cos() + 0.08 * (4. * PI * at).cos())
        })
        .collect();
    let sum: f32 = weights.iter().sum();
    weights.iter_mut().for_each(|weight| *weight /= sum);
    weights
}
