//! O que se grava: o microfone e, numa reunião, o som do computador no outro
//! canal. O microfone marca o tempo: com cada pedaço dele vai outro do mesmo
//! tamanho do computador, que só entrega som enquanto algo toca.

use std::sync::Arc;
use std::time::Duration;

use crate::input::{Input, InputError, Stream};
use crate::mix::Mix;
use crate::mono::Mono;
use crate::recorder::RecordError;

/// Taxa gravada; sozinho, um microfone que entrega menos fica na dele.
pub(crate) const RATE: u32 = 16_000;

/// Um aparelho a abrir: por onde e qual. Sem escolha, o do sistema.
#[derive(Clone)]
pub struct Source {
    pub input: Arc<dyn Input>,
    pub device: Option<String>,
}

impl Source {
    pub(crate) fn open(&self) -> Result<Box<dyn Stream>, InputError> {
        self.input.open(self.device.as_deref())
    }
}

pub(crate) struct Sources {
    microphone: Mono,
    computer: Option<Mix>,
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
        let computer = computer.map(Mix::open).transpose();
        Ok(Self {
            microphone,
            computer: computer.map_err(RecordError::Computer)?,
            rate,
            failed: None,
        })
    }

    /// Um, ou dois: o microfone e o computador.
    pub(crate) fn channels(&self) -> u16 {
        1 + u16::from(self.computer.is_some())
    }

    /// Não sobrou saída nenhuma para ouvir.
    pub(crate) fn lost_computer(&self) -> bool {
        self.computer.as_ref().is_some_and(Mix::lost)
    }

    /// Passa a ouvir todas as saídas do computador.
    pub(crate) fn hear_all(&mut self) {
        if let Some(computer) = &mut self.computer {
            computer.hear_all();
        }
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
