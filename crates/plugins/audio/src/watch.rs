//! A vigia do som que falta, do computador numa reunião ou do microfone: isso se
//! descobre durante a gravação, e não depois.

use crate::recorder::Missing;

/// Abaixo disto (-60 dB), do computador só vem silêncio.
const AUDIBLE: f32 = 1e-3;
/// Quantos segundos seguidos sem som levam a avisar.
const PATIENCE: u64 = 60;
/// E depois de [`ENOUGH`]: os participantes ficam calados, mas a reunião também
/// pode ter passado para outra saída.
const LONG_PATIENCE: u64 = 300;
/// Quantos segundos de som, ao todo, mostram que se ouve a saída certa. Com
/// menos, pode ter sido só um aviso do Windows.
const ENOUGH: u64 = 10;

pub(crate) struct Watch {
    /// Quadros por segundo.
    rate: u64,
    /// Quadros com som, ao todo, desde que se ouve o que se ouve agora.
    sound: u64,
    /// Quadros seguidos sem som.
    quiet: u64,
    /// O que faltava da última vez que se perguntou.
    missing: Option<Missing>,
    /// Nada tocou desde o começo da gravação.
    pub(crate) silent: bool,
}

impl Watch {
    pub(crate) fn new(rate: u32) -> Self {
        Self {
            rate: u64::from(rate),
            sound: 0,
            quiet: 0,
            missing: None,
            silent: true,
        }
    }

    /// Mais um quadro gravado do computador.
    pub(crate) fn hear(&mut self, sample: f32) {
        if sample.abs() > AUDIBLE {
            // Todo som passa pelo zero: menos de 100 ms de silêncio é dele.
            let inside = self.quiet < self.rate / 10;
            self.sound += if inside { self.quiet + 1 } else { 1 };
            self.quiet = 0;
            self.silent = false;
        } else {
            self.quiet += 1;
        }
    }

    /// Passou-se a ouvir outras saídas: a contagem recomeça.
    pub(crate) fn restart(&mut self) {
        (self.sound, self.quiet, self.missing) = (0, 0, None);
    }

    /// O que falta agora, se mudou desde a última pergunta. `lost` diz que não
    /// há saída nenhuma.
    pub(crate) fn news(&mut self, lost: bool) -> Option<Option<Missing>> {
        let enough = self.sound >= ENOUGH * self.rate;
        let patience = if enough { LONG_PATIENCE } else { PATIENCE };
        let missing = if lost {
            Some(Missing::Lost)
        } else if self.quiet >= patience * self.rate {
            Some(Missing::Quiet)
        } else if enough {
            None
        } else {
            // Um som curto não desfaz o aviso.
            self.missing.filter(|missing| *missing == Missing::Quiet)
        };
        let changed = missing != self.missing;
        self.missing = missing;
        changed.then_some(missing)
    }
}

/// Abaixo disto (-80 dB) o microfone está mudo: o ruído de uma sala quieta passa.
const NOISE: f32 = 1e-4;

/// O microfone que ainda não deu som nenhum. Depois do primeiro som não há mais o
/// que vigiar: um fone que corta o ruído fica em zero enquanto a pessoa só ouve.
pub(crate) struct Mute {
    /// Quadros por segundo.
    rate: u64,
    /// Quadros gravados, e quantos deles com som.
    heard: u64,
    sound: u64,
    /// Já se disse que ele está mudo.
    told: bool,
}

impl Mute {
    pub(crate) fn new(rate: u32) -> Self {
        Self {
            rate: u64::from(rate),
            heard: 0,
            sound: 0,
            told: false,
        }
    }

    /// Mais um quadro gravado do microfone.
    pub(crate) fn hear(&mut self, sample: f32) {
        self.heard += 1;
        self.sound += u64::from(sample.abs() > NOISE);
    }

    /// Só veio silêncio, ou o estalo de um fone ao ligar: menos de 50 ms.
    pub(crate) fn is_mute(&self) -> bool {
        self.sound < self.rate / 20
    }

    /// Se passou a faltar som, ou se ele chegou, desde a última pergunta.
    pub(crate) fn news(&mut self) -> Option<Option<Missing>> {
        let missing = self.is_mute() && self.heard >= PATIENCE * self.rate;
        let changed = missing != self.told;
        self.told = missing;
        changed.then(|| missing.then_some(Missing::Quiet))
    }
}
