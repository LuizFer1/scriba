//! O que se grava: o microfone e, numa reunião, o som do computador no outro
//! canal. O microfone marca o tempo: com cada pedaço dele vai outro do mesmo
//! tamanho do computador, que só entrega som enquanto algo toca.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use crate::input::{Input, InputError, Stream};
use crate::mono::Mono;
use crate::recorder::RecordError;

/// Taxa gravada; sozinho, um microfone que entrega menos fica na dele.
const RATE: u32 = 16_000;
/// O atraso com que o som do computador é gravado: um pedaço que demore menos
/// que isto não abre um buraco na fala.
const SLACK: usize = RATE as usize / 20;
/// O mais que ele pode atrasar. Os relógios dos dois aparelhos não são iguais:
/// o que passar disto, umas poucas amostras de cada vez, é descartado.
const LIMIT: usize = RATE as usize / 5;

/// Um aparelho a abrir: por onde e qual. Sem escolha, o do sistema.
#[derive(Clone)]
pub struct Source {
    pub input: Arc<dyn Input>,
    pub device: Option<String>,
}

impl Source {
    fn open(&self) -> Result<Box<dyn Stream>, InputError> {
        self.input.open(self.device.as_deref())
    }
}

pub(crate) struct Sources {
    microphone: Mono,
    computer: Option<Computer>,
    pub(crate) rate: u32,
    /// O microfone parou depois de entregar o último pedaço.
    failed: Option<InputError>,
}

impl Sources {
    pub(crate) fn open(
        microphone: &Source,
        computer: Option<&Source>,
    ) -> Result<Self, RecordError> {
        let own = microphone.open().map_err(RecordError::Input)?;
        let rate = match computer {
            Some(_) => RATE,
            None => own.rate().min(RATE),
        };
        let microphone = Mono::new(own, rate).map_err(RecordError::Input)?;
        let opened = computer.map(|source| Mono::new(source.open()?, rate));
        let computer = opened.transpose().map_err(RecordError::Computer)?;
        Ok(Self {
            microphone,
            computer: computer.map(Computer::new),
            rate,
            failed: None,
        })
    }

    /// Um, ou dois: o microfone e o computador.
    pub(crate) fn channels(&self) -> u16 {
        1 + u16::from(self.computer.is_some())
    }

    /// A saída que se ouvia sumiu.
    pub(crate) fn lost_computer(&self) -> bool {
        self.computer.as_ref().is_some_and(|computer| computer.lost)
    }

    /// Espera até `wait` por mais som do microfone, com os canais intercalados;
    /// vazio se nada chegou.
    pub(crate) fn read(&mut self, wait: Duration) -> Result<Vec<f32>, InputError> {
        let Some(computer) = &mut self.computer else {
            return self.microphone.read(wait);
        };
        if let Some(error) = self.failed.take() {
            return Err(error);
        }
        let mut own = self.microphone.read(wait)?;
        if own.is_empty() {
            return Ok(own);
        }
        // As duas filas se esvaziam juntas: com o disco lento, o que se juntou
        // nas duas é do mesmo tempo, e não atraso de uma.
        loop {
            match self.microphone.read(Duration::ZERO) {
                Ok(more) if more.is_empty() => break,
                Ok(more) => own.extend(more),
                Err(error) => {
                    self.failed = Some(error);
                    break;
                }
            }
        }
        Ok(computer.beside(&own))
    }

    /// O fim que os filtros seguravam.
    pub(crate) fn finish(&mut self) -> Vec<f32> {
        let own = self.microphone.finish();
        match &mut self.computer {
            Some(computer) => computer.beside(&own),
            None => own,
        }
    }
}

struct Computer {
    sound: Mono,
    /// O que já chegou e ainda não foi gravado.
    held: VecDeque<f32>,
    /// Silêncio a gravar antes do que está em `held`.
    delay: usize,
    lost: bool,
}

impl Computer {
    fn new(sound: Mono) -> Self {
        Self {
            sound,
            held: VecDeque::new(),
            delay: 0,
            lost: false,
        }
    }

    /// `own`, do microfone, com o mesmo tanto de som do computador ao lado.
    fn beside(&mut self, own: &[f32]) -> Vec<f32> {
        let silent = self.held.is_empty();
        self.fetch();
        if silent && !self.held.is_empty() {
            // Voltou a tocar. O último que chegou é de agora, como o último do
            // microfone.
            self.delay = (own.len() + SLACK).saturating_sub(self.held.len());
        }
        let both = own.iter().flat_map(|own| [*own, self.next()]).collect();
        let excess = self.held.len().saturating_sub(LIMIT);
        self.held.drain(..excess);
        both
    }

    fn next(&mut self) -> f32 {
        if self.delay > 0 {
            self.delay -= 1;
            return 0.;
        }
        self.held.pop_front().unwrap_or_default()
    }

    /// Junta a `held` tudo o que chegou.
    fn fetch(&mut self) {
        while !self.lost {
            match self.sound.read(Duration::ZERO) {
                Ok(more) if more.is_empty() => return,
                Ok(more) => self.held.extend(more),
                Err(_) => self.lost = true,
            }
        }
    }
}
